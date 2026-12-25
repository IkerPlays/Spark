//! Runs a copy of a scene: gravity, box collisions and player control.
//! Collisions use axis aligned boxes, so rotation is not taken into account.

use crate::scene::{Body, Kind, Scene, Transform};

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
    pub jump: bool,
}

struct Mover {
    id: u64,
    player: bool,
    velocity: (f32, f32),
    grounded: bool,
    start: (f32, f32),
}

pub struct Runtime {
    pub scene: Scene,
    movers: Vec<Mover>,
    pending: f32,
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
    pub fn new(scene: &Scene) -> Self {
        let movers = scene
            .nodes
            .iter()
            .filter(|n| matches!(n.body, Body::Dynamic | Body::Player))
            .map(|n| Mover {
                id: n.id,
                player: n.body == Body::Player,
                velocity: (0.0, 0.0),
                grounded: false,
                start: (n.x, n.y),
            })
            .collect();
        Self {
            scene: scene.clone(),
            movers,
            pending: 0.0,
        }
    }

    /// Advances the game by `seconds` using fixed steps.
    pub fn update(&mut self, seconds: f32, input: Input) {
        // A long stall (window dragged, app paused) must not teleport bodies.
        self.pending = (self.pending + seconds).min(0.25);
        while self.pending >= STEP {
            self.pending -= STEP;
            self.step(input);
        }
    }

    fn step(&mut self, input: Input) {
        let solids: Vec<u64> = self
            .scene
            .nodes
            .iter()
            .filter(|n| n.body == Body::Static)
            .map(|n| n.id)
            .collect();
        for mover in &mut self.movers {
            let (mut vx, mut vy) = mover.velocity;
            if mover.player {
                vx = PLAYER_SPEED * (f32::from(input.right) - f32::from(input.left));
                if input.jump && mover.grounded {
                    vy = -JUMP_SPEED;
                }
            }
            vy = (vy + GRAVITY * STEP).min(MAX_FALL);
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
    fn falls_lands_walks_and_jumps() {
        let (scene, id) = scene();
        let mut runtime = Runtime::new(&scene);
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
        let mut runtime = Runtime::new(&scene);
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
}
