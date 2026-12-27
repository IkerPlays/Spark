//! Particle emitters. Where every particle is depends only on the time, so the
//! editor and the game show the same without keeping any state.

use crate::scene::Node;

/// More than this would be slow on phones.
pub const MOST: u32 = 300;

/// One particle, from the emitter, in scene space: y grows downwards.
pub struct Particle {
    pub offset: [f32; 3],
    /// Shrinks from 1 to 0 as it gets old.
    pub size: f32,
}

/// A number from 0 to 1 that looks random but is always the same.
fn noise(seed: u64) -> f32 {
    let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((x ^ (x >> 31)) >> 40) as f32 / (1 << 24) as f32
}

pub fn at(node: &Node, time: f32) -> impl Iterator<Item = Particle> + '_ {
    let amount = node.amount.clamp(1, MOST);
    let lifetime = node.lifetime.clamp(0.1, 30.0);
    (0..amount).map(move |index| {
        // Their births are spread evenly over one lifetime.
        let clock = time + lifetime * index as f32 / amount as f32;
        let age = clock.rem_euclid(lifetime);
        let life = (clock / lifetime).floor().max(0.0) as u64;
        let seed = (u64::from(index) << 32) | life;
        let tilt = node.spread.clamp(0.0, 180.0).to_radians() * noise(seed ^ 1).sqrt();
        let around = noise(seed ^ 2) * std::f32::consts::TAU;
        let speed = node.speed * (0.7 + 0.6 * noise(seed ^ 3));
        let (tilt_sin, tilt_cos) = tilt.sin_cos();
        let (around_sin, around_cos) = around.sin_cos();
        let fall = node.gravity * age * age / 2.0;
        Particle {
            offset: [
                tilt_sin * around_cos * speed * age,
                -tilt_cos * speed * age + fall,
                tilt_sin * around_sin * speed * age,
            ],
            size: 1.0 - age / lifetime,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particles_rise_shrink_and_start_again() {
        let node = Node {
            amount: 10,
            lifetime: 2.0,
            spread: 0.0,
            gravity: 0.0,
            ..Default::default()
        };
        let now: Vec<Particle> = at(&node, 0.5).collect();
        assert_eq!(now.len(), 10);
        assert!(now.iter().all(|p| p.offset[1] <= 0.0 && p.size > 0.0));
        let first = at(&node, 0.5).next().unwrap();
        assert!((first.size - 0.75).abs() < 0.001);
        assert!((at(&node, 2.5).next().unwrap().size - 0.75).abs() < 0.001);
    }
}
