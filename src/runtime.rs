//! Runs a copy of a scene: gravity, box collisions and player control.
//! Collisions use axis aligned boxes, so rotation is not taken into account.

use std::collections::BTreeMap;

use crate::{
    scene::{Body, Kind, Scene, Transform},
    script::{Context, Script},
};

const STEP: f32 = 1.0 / 120.0;
const GRAVITY: f32 = 1800.0;
const PLAYER_SPEED: f32 = 320.0;
const JUMP_SPEED: f32 = 700.0;
const MAX_FALL: f32 = 1500.0;
/// Bodies that fall below this go back to where they started.
const FLOOR: f32 = 3000.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
    pub jump: bool,
}

struct Mover {
    id: u64,
    player: bool,
    /// Moves in every direction and does not fall.
    top_down: bool,
    velocity: (f32, f32),
    grounded: bool,
    start: (f32, f32),
}

pub struct Runtime {
    pub scene: Scene,
    movers: Vec<Mover>,
    scripts: Vec<(u64, Script)>,
    pending: f32,
    time: f32,
    /// Set when a script asks for another scene; the host loads it.
    pub next_scene: Option<String>,
    /// Sounds asked for since the host last took them.
    pub sounds: Vec<String>,
    /// Script problems, at most one per node.
    pub errors: Vec<String>,
}

#[derive(Clone, Copy)]
struct Aabb {
    x: f32,
    y: f32,
    half_w: f32,
    half_h: f32,
}

impl Aabb {
    fn overlaps(&self, other: &Self) -> bool {
        // A small margin lets boxes touch without counting as a collision.
        (self.x - other.x).abs() < self.half_w + other.half_w - 0.01
            && (self.y - other.y).abs() < self.half_h + other.half_h - 0.01
    }
}

fn bounds(scene: &Scene, id: u64) -> Option<Aabb> {
    let node = scene.get(id)?;
    let world = scene.world(id);
    let height = match node.kind {
        Kind::Circle => node.width,
        _ => node.height,
    };
    Some(Aabb {
        x: world.x,
        y: world.y,
        half_w: node.width * world.scale / 2.0,
        half_h: height * world.scale / 2.0,
    })
}

/// Moves a node by an offset given in scene space.
fn shift(scene: &mut Scene, id: u64, dx: f32, dy: f32) {
    let parent = scene.get(id).and_then(|n| n.parent);
    let base = parent.map_or(Transform::IDENTITY, |p| scene.world(p));
    let (lx, ly) = base.unapply(base.x + dx, base.y + dy);
    if let Some(node) = scene.get_mut(id) {
        node.x += lx;
        node.y += ly;
    }
}

impl Runtime {
    /// `sources` maps script file names to their text.
    pub fn new(scene: &Scene, sources: &BTreeMap<String, String>) -> Self {
        let mut scripts = Vec::new();
        let mut errors = Vec::new();
        for node in scene.nodes.iter().filter(|n| !n.script.is_empty()) {
            let compiled = sources
                .get(&node.script)
                .ok_or_else(|| "file not found".to_string())
                .and_then(|source| Script::compile(source));
            match compiled {
                Ok(script) => scripts.push((node.id, script)),
                Err(err) => errors.push(format!("{}: {err}", node.script)),
            }
        }
        let movers = scene
            .nodes
            .iter()
            .filter(|n| matches!(n.body, Body::Dynamic | Body::Player | Body::TopDown))
            .map(|n| Mover {
                id: n.id,
                player: n.body == Body::Player,
                top_down: n.body == Body::TopDown,
                velocity: (0.0, 0.0),
                grounded: false,
                start: (n.x, n.y),
            })
            .collect();
        Self {
            scene: scene.clone(),
            movers,
            scripts,
            pending: 0.0,
            time: 0.0,
            next_scene: None,
            sounds: Vec::new(),
            errors,
        }
    }

    /// Whether a player moves up and down, which touch screens need buttons for.
    pub fn top_down(&self) -> bool {
        self.movers.iter().any(|m| m.top_down)
    }

    /// Where the game camera looks: the first node that asks to be followed.
    pub fn camera(&self) -> (f32, f32) {
        self.scene
            .nodes
            .iter()
            .find(|n| n.follow)
            .map_or((0.0, 0.0), |n| {
                let world = self.scene.world(n.id);
                (world.x, world.y)
            })
    }

    /// Advances the game by `seconds` using fixed steps.
    pub fn update(&mut self, seconds: f32, input: Input) {
        // A long stall (window dragged, app paused) must not teleport bodies.
        self.pending = (self.pending + seconds).min(0.25);
        // Once a scene change is asked for, this one stops.
        while self.pending >= STEP && self.next_scene.is_none() {
            self.pending -= STEP;
            self.step(input);
        }
    }

    /// Names of the visible nodes overlapping `id`.
    fn touching(&self, id: u64) -> Vec<String> {
        let Some(own) = bounds(&self.scene, id) else {
            return Vec::new();
        };
        self.scene
            .nodes
            .iter()
            .filter(|n| n.id != id && n.visible && n.kind != Kind::Empty)
            .filter(|n| bounds(&self.scene, n.id).is_some_and(|b| own.overlaps(&b)))
            .map(|n| n.name.clone())
            .collect()
    }

    fn run_scripts(&mut self, input: Input) {
        let mut scripts = std::mem::take(&mut self.scripts);
        scripts.retain_mut(|(id, script)| {
            let id = *id;
            if self.scene.get(id).is_none() {
                return false;
            }
            let touching = self.touching(id);
            let mover = self.movers.iter_mut().find(|m| m.id == id);
            let mut velocity = mover.as_ref().map_or((0.0, 0.0), |m| m.velocity);
            let context = Context {
                dt: STEP,
                time: self.time,
                grounded: mover.as_ref().is_some_and(|m| m.grounded),
                left: input.left,
                right: input.right,
                up: input.up,
                down: input.down,
                jump: input.jump,
                touching,
            };
            let Some(node) = self.scene.get_mut(id) else {
                return false;
            };
            let result = script.run(node, &mut velocity, context);
            let name = node.script.clone();
            if let Some(mover) = mover {
                mover.velocity = velocity;
            }
            if let Ok(request) = &result {
                if let Some(sound) = &request.sound {
                    if self.sounds.len() < 16 && !self.sounds.contains(sound) {
                        self.sounds.push(sound.clone());
                    }
                }
                if request.go_to.is_some() {
                    self.next_scene.clone_from(&request.go_to);
                }
            }
            match result.map(|request| request.destroy) {
                Ok(false) => true,
                Ok(true) => {
                    self.scene.remove(id);
                    let scene = &self.scene;
                    self.movers.retain(|m| scene.get(m.id).is_some());
                    false
                }
                Err(err) => {
                    // A broken script stops instead of repeating its error.
                    self.errors.push(format!("{name}: {err}"));
                    false
                }
            }
        });
        self.scripts = scripts;
    }

    fn step(&mut self, input: Input) {
        self.time += STEP;
        // Player input first, so that scripts can override it.
        for mover in self.movers.iter_mut().filter(|m| m.player) {
            mover.velocity.0 = PLAYER_SPEED * (f32::from(input.right) - f32::from(input.left));
            if input.jump && mover.grounded {
                mover.velocity.1 = -JUMP_SPEED;
            }
        }
        for mover in self.movers.iter_mut().filter(|m| m.top_down) {
            let x = f32::from(input.right) - f32::from(input.left);
            let y = f32::from(input.down) - f32::from(input.up);
            // Diagonals are not faster.
            let speed = PLAYER_SPEED / x.hypot(y).max(1.0);
            mover.velocity = (x * speed, y * speed);
        }
        self.run_scripts(input);
        let solids: Vec<u64> = self
            .scene
            .nodes
            .iter()
            .filter(|n| n.body == Body::Static)
            .map(|n| n.id)
            .collect();
        for mover in &mut self.movers {
            let (mut vx, mut vy) = mover.velocity;
            if !mover.top_down {
                vy = (vy + GRAVITY * STEP).min(MAX_FALL);
            }
            mover.grounded = false;

            // One axis at a time, so sliding along surfaces works.
            for horizontal in [true, false] {
                let speed = if horizontal { vx } else { vy };
                let (dx, dy) = if horizontal {
                    (speed * STEP, 0.0)
                } else {
                    (0.0, speed * STEP)
                };
                shift(&mut self.scene, mover.id, dx, dy);
                for solid in &solids {
                    let (Some(a), Some(b)) =
                        (bounds(&self.scene, mover.id), bounds(&self.scene, *solid))
                    else {
                        continue;
                    };
                    if speed == 0.0 || !a.overlaps(&b) {
                        continue;
                    }
                    if horizontal {
                        let edge = b.half_w + a.half_w;
                        let target = b.x - edge * speed.signum();
                        shift(&mut self.scene, mover.id, target - a.x, 0.0);
                        vx = 0.0;
                    } else {
                        let edge = b.half_h + a.half_h;
                        let target = b.y - edge * speed.signum();
                        shift(&mut self.scene, mover.id, 0.0, target - a.y);
                        mover.grounded = speed > 0.0;
                        vy = 0.0;
                    }
                }
            }
            mover.velocity = (vx, vy);

            if self.scene.world(mover.id).y > FLOOR {
                if let Some(node) = self.scene.get_mut(mover.id) {
                    (node.x, node.y) = mover.start;
                }
                mover.velocity = (0.0, 0.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Node;

    fn scene() -> (Scene, u64) {
        let mut scene = Scene::default();
        let player = scene.add(Node {
            body: Body::Player,
            width: 40.0,
            height: 40.0,
            ..Default::default()
        });
        scene.add(Node {
            body: Body::Static,
            width: 1000.0,
            height: 20.0,
            y: 200.0,
            ..Default::default()
        });
        (scene, player)
    }

    fn run(runtime: &mut Runtime, seconds: f32, input: Input) {
        for _ in 0..(seconds * 60.0) as u32 {
            runtime.update(1.0 / 60.0, input);
        }
    }

    #[test]
    fn top_down_players_walk_without_falling() {
        let mut scene = Scene::default();
        let id = scene.add(Node {
            body: Body::TopDown,
            width: 40.0,
            height: 40.0,
            ..Default::default()
        });
        let mut runtime = Runtime::new(&scene, &BTreeMap::new());
        run(&mut runtime, 1.0, Input::default());
        assert_eq!(runtime.scene.world(id).y, 0.0);
        let up = Input {
            up: true,
            ..Default::default()
        };
        run(&mut runtime, 0.5, up);
        assert!(runtime.scene.world(id).y < -50.0);
    }

    #[test]
    fn falls_lands_walks_and_jumps() {
        let (scene, id) = scene();
        let mut runtime = Runtime::new(&scene, &BTreeMap::new());
        run(&mut runtime, 1.0, Input::default());
        let landed = runtime.scene.world(id);
        assert!((landed.y - 170.0).abs() < 0.5, "{landed:?}");

        let right = Input {
            right: true,
            ..Default::default()
        };
        run(&mut runtime, 0.5, right);
        assert!((runtime.scene.world(id).x - 160.0).abs() < 8.0);

        let jump = Input {
            jump: true,
            ..Default::default()
        };
        run(&mut runtime, 0.2, jump);
        assert!(runtime.scene.world(id).y < 100.0);
        assert_eq!(
            scene.get(id).unwrap().y,
            0.0,
            "the edited scene is untouched"
        );
    }

    #[test]
    fn scripts_move_and_destroy_nodes() {
        let (mut scene, player) = scene();
        let coin = scene.add(Node {
            name: "Coin".into(),
            y: 170.0,
            x: 100.0,
            width: 20.0,
            height: 20.0,
            script: "coin.rhai".into(),
            ..Default::default()
        });
        scene.get_mut(player).unwrap().name = "Player".into();
        let sources = BTreeMap::from([(
            "coin.rhai".to_string(),
            "rotation += 1; if touching.contains(\"Player\") { destroy = true; }".to_string(),
        )]);
        let mut runtime = Runtime::new(&scene, &sources);
        run(&mut runtime, 0.5, Input::default());
        assert!(runtime.scene.get(coin).unwrap().rotation > 0.0);
        let right = Input {
            right: true,
            ..Default::default()
        };
        run(&mut runtime, 1.0, right);
        assert!(runtime.scene.get(coin).is_none());
        assert!(runtime.errors.is_empty(), "{:?}", runtime.errors);
    }

    #[test]
    fn walls_stop_and_the_void_respawns() {
        let (mut scene, id) = scene();
        scene.add(Node {
            body: Body::Static,
            width: 20.0,
            height: 300.0,
            x: 100.0,
            y: 50.0,
            ..Default::default()
        });
        let mut runtime = Runtime::new(&scene, &BTreeMap::new());
        let right = Input {
            right: true,
            ..Default::default()
        };
        run(&mut runtime, 1.5, right);
        assert!((runtime.scene.world(id).x - 70.0).abs() < 0.5);

        let left = Input {
            left: true,
            ..Default::default()
        };
        run(&mut runtime, 8.0, left);
        assert!(runtime.scene.world(id).y < FLOOR + 1.0);
    }

    #[test]
    fn scripts_can_ask_for_another_scene() {
        let mut scene = Scene::default();
        scene.add(crate::scene::Node {
            script: "door.rhai".into(),
            ..Default::default()
        });
        let sources = BTreeMap::from([("door.rhai".into(), "go_to = \"level2\";".into())]);
        let mut runtime = Runtime::new(&scene, &sources);
        runtime.update(0.1, Input::default());
        assert_eq!(runtime.next_scene.as_deref(), Some("level2"));
    }
}
