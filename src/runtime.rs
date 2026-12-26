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
    velocity: [f32; 3],
    grounded: bool,
    start: [f32; 3],
}

pub struct Runtime {
    pub scene: Scene,
    /// A 3D scene: players also move along z and boxes collide in three axes.
    pub space: bool,
    movers: Vec<Mover>,
    scripts: Vec<(u64, Script)>,
    pending: f32,
    time: f32,
    /// Set when a script asks for another scene; the host loads it.
    pub next_scene: Option<String>,
    /// Sounds asked for since the host last took them.
    pub sounds: Vec<String>,
    /// The track a script asked for since the host last took it.
    pub music: Option<String>,
    /// Script problems, at most one per node.
    pub errors: Vec<String>,
}

/// A box aligned with the axes. 2D scenes keep every box at z = 0.
#[derive(Clone, Copy)]
struct Aabb {
    center: [f32; 3],
    half: [f32; 3],
}

impl Aabb {
    fn overlaps(&self, other: &Self) -> bool {
        // A small margin lets boxes touch without counting as a collision.
        (0..3).all(|axis| {
            (self.center[axis] - other.center[axis]).abs()
                < self.half[axis] + other.half[axis] - 0.01
        })
    }
}

fn bounds(scene: &Scene, id: u64, space: bool) -> Option<Aabb> {
    let node = scene.get(id)?;
    let (height, depth) = match node.kind {
        Kind::Circle => (node.width, node.width),
        _ => (node.height, node.depth),
    };
    let (center, scale, depth) = if space {
        let (center, _, scale) = scene.world3(id);
        (center, scale, depth)
    } else {
        let world = scene.world(id);
        ([world.x, world.y, 0.0], world.scale, 1.0)
    };
    Some(Aabb {
        center,
        half: [node.width, height, depth].map(|side| side * scale / 2.0),
    })
}

/// Moves a node along one axis of the scene.
fn shift(scene: &mut Scene, id: u64, axis: usize, by: f32, space: bool) {
    let mut offset = [0.0; 3];
    offset[axis] = by;
    if space {
        scene.shift3(id, offset);
        return;
    }
    let parent = scene.get(id).and_then(|n| n.parent);
    let base = parent.map_or(Transform::IDENTITY, |p| scene.world(p));
    let (lx, ly) = base.unapply(base.x + offset[0], base.y + offset[1]);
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
                velocity: [0.0; 3],
                grounded: false,
                start: [n.x, n.y, n.z],
            })
            .collect();
        Self {
            scene: scene.clone(),
            space: false,
            movers,
            scripts,
            pending: 0.0,
            time: 0.0,
            next_scene: None,
            sounds: Vec::new(),
            music: None,
            errors,
        }
    }

    /// Whether a player moves up and down, which touch screens need buttons for.
    pub fn top_down(&self) -> bool {
        self.movers.iter().any(|m| m.top_down)
    }

    /// Seconds since the scene started, for animations.
    pub fn time(&self) -> f32 {
        self.time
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
        let Some(own) = bounds(&self.scene, id, self.space) else {
            return Vec::new();
        };
        self.scene
            .nodes
            .iter()
            .filter(|n| n.id != id && n.visible && n.kind != Kind::Empty)
            .filter(|n| bounds(&self.scene, n.id, self.space).is_some_and(|b| own.overlaps(&b)))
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
            let mut velocity = mover.as_ref().map_or([0.0; 3], |m| m.velocity);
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
                if request.music.is_some() {
                    self.music.clone_from(&request.music);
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
        let x = f32::from(input.right) - f32::from(input.left);
        // Up walks away from the camera in 3D; on a flat screen it goes up.
        let z = f32::from(input.up) - f32::from(input.down);
        for mover in &mut self.movers {
            // Diagonals are not faster.
            let speed = PLAYER_SPEED / x.hypot(z).max(1.0);
            if mover.player {
                mover.velocity[0] = x * PLAYER_SPEED;
                if self.space {
                    mover.velocity[0] = x * speed;
                    mover.velocity[2] = z * speed;
                }
                if input.jump && mover.grounded {
                    mover.velocity[1] = -JUMP_SPEED;
                }
            } else if mover.top_down {
                mover.velocity = if self.space {
                    [x * speed, 0.0, z * speed]
                } else {
                    [x * speed, -z * speed, 0.0]
                };
            }
        }
        self.run_scripts(input);
        let solids: Vec<u64> = self
            .scene
            .nodes
            .iter()
            .filter(|n| n.body == Body::Static)
            .map(|n| n.id)
            .collect();
        let space = self.space;
        for mover in &mut self.movers {
            let mut velocity = mover.velocity;
            if !mover.top_down {
                velocity[1] = (velocity[1] + GRAVITY * STEP).min(MAX_FALL);
            }
            mover.grounded = false;

            // One axis at a time, so sliding along surfaces works.
            for axis in 0..if space { 3 } else { 2 } {
                let speed = velocity[axis];
                shift(&mut self.scene, mover.id, axis, speed * STEP, space);
                for solid in &solids {
                    let (Some(a), Some(b)) = (
                        bounds(&self.scene, mover.id, space),
                        bounds(&self.scene, *solid, space),
                    ) else {
                        continue;
                    };
                    if speed == 0.0 || !a.overlaps(&b) {
                        continue;
                    }
                    let edge = b.half[axis] + a.half[axis];
                    let target = b.center[axis] - edge * speed.signum();
                    let back = target - a.center[axis];
                    shift(&mut self.scene, mover.id, axis, back, space);
                    if axis == 1 {
                        mover.grounded = speed > 0.0;
                    }
                    velocity[axis] = 0.0;
                }
            }
            mover.velocity = velocity;

            let height = if space {
                self.scene.world3(mover.id).0[1]
            } else {
                self.scene.world(mover.id).y
            };
            if height > FLOOR {
                if let Some(node) = self.scene.get_mut(mover.id) {
                    [node.x, node.y, node.z] = mover.start;
                }
                mover.velocity = [0.0; 3];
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
    fn walks_in_depth_and_is_stopped_by_walls_in_3d() {
        let mut scene = Scene::default();
        let id = scene.add(Node {
            body: Body::Player,
            width: 40.0,
            height: 40.0,
            depth: 40.0,
            ..Default::default()
        });
        for (y, z, height, depth) in [(30.0, 0.0, 20.0, 800.0), (0.0, 120.0, 200.0, 20.0)] {
            scene.add(Node {
                body: Body::Static,
                width: 400.0,
                y,
                z,
                height,
                depth,
                ..Default::default()
            });
        }
        let mut runtime = Runtime::new(&scene, &BTreeMap::new());
        runtime.space = true;
        let forward = Input {
            up: true,
            ..Default::default()
        };
        run(&mut runtime, 1.5, forward);
        let (at, ..) = runtime.scene.world3(id);
        assert!(at[1].abs() < 0.5 && (at[2] - 90.0).abs() < 0.5, "{at:?}");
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
