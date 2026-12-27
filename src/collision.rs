//! How far two shapes have to move apart. Boxes may be turned around the
//! vertical axis, as nodes of a 3D scene are.

/// A vector in scene space.
pub type Vector = [f32; 3];

#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub center: Vector,
    /// Half of the width, height and depth. A ball uses the width.
    pub half: Vector,
    /// Degrees around the vertical axis.
    pub yaw: f32,
    pub round: bool,
}

/// The shortest move that takes `a` out of `b`, if they overlap.
pub fn push_out(a: &Shape, b: &Shape) -> Option<Vector> {
    match (a.round, b.round) {
        (true, true) => balls(a, b),
        (true, false) => ball_and_box(a, b),
        (false, true) => ball_and_box(b, a).map(|v| v.map(|c| -c)),
        (false, false) => boxes(a, b),
    }
}

fn apart(a: &Shape, b: &Shape) -> Vector {
    std::array::from_fn(|i| a.center[i] - b.center[i])
}

fn length(v: Vector) -> f32 {
    v.iter().map(|c| c * c).sum::<f32>().sqrt()
}

fn balls(a: &Shape, b: &Shape) -> Option<Vector> {
    let from = apart(a, b);
    let distance = length(from);
    let overlap = a.half[0] + b.half[0] - distance;
    (overlap > 0.0).then(|| {
        if distance < 1e-4 {
            [0.0, -overlap, 0.0]
        } else {
            from.map(|c| c / distance * overlap)
        }
    })
}

/// Turns a vector from scene space into that of a box turned `yaw` degrees,
/// and back with the opposite angle.
fn turn(v: Vector, yaw: f32) -> Vector {
    let (sin, cos) = yaw.to_radians().sin_cos();
    [v[0] * cos + v[2] * sin, v[1], v[2] * cos - v[0] * sin]
}

fn ball_and_box(ball: &Shape, solid: &Shape) -> Option<Vector> {
    let center = turn(apart(ball, solid), solid.yaw);
    let radius = ball.half[0];
    let nearest: Vector = std::array::from_fn(|i| center[i].clamp(-solid.half[i], solid.half[i]));
    let from: Vector = std::array::from_fn(|i| center[i] - nearest[i]);
    let distance = length(from);
    let out = if distance > 1e-4 {
        if distance >= radius {
            return None;
        }
        from.map(|c| c / distance * (radius - distance))
    } else {
        // The centre is inside: leave through the closest side.
        let axis = (0..3)
            .min_by(|i, j| {
                let left = |i: &usize| solid.half[*i] - center[*i].abs();
                left(i).total_cmp(&left(j))
            })
            .unwrap_or(1);
        let mut out = [0.0; 3];
        out[axis] = (solid.half[axis] - center[axis].abs() + radius).copysign(center[axis]);
        out
    };
    Some(turn(out, -solid.yaw))
}

fn boxes(a: &Shape, b: &Shape) -> Option<Vector> {
    let from = apart(a, b);
    let height = a.half[1] + b.half[1] - from[1].abs();
    if height <= 0.0 {
        return None;
    }
    let mut best = (height, [0.0, height.copysign(from[1]), 0.0]);
    // Seen from above, two rectangles are apart if a side of either one
    // separates them.
    let sides = |yaw: f32| {
        let (sin, cos) = yaw.to_radians().sin_cos();
        [(cos, sin), (-sin, cos)]
    };
    let (of_a, of_b) = (sides(a.yaw), sides(b.yaw));
    let reach = |shape: &Shape, sides: [(f32, f32); 2], (x, z): (f32, f32)| {
        (sides[0].0 * x + sides[0].1 * z).abs() * shape.half[0]
            + (sides[1].0 * x + sides[1].1 * z).abs() * shape.half[2]
    };
    for side in of_a.into_iter().chain(of_b) {
        let distance = from[0] * side.0 + from[2] * side.1;
        let overlap = reach(a, of_a, side) + reach(b, of_b, side) - distance.abs();
        if overlap <= 0.01 {
            return None;
        }
        if overlap < best.0 {
            let signed = overlap.copysign(distance);
            best = (overlap, [side.0 * signed, 0.0, side.1 * signed]);
        }
    }
    Some(best.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(center: Vector, half: Vector, yaw: f32, round: bool) -> Shape {
        Shape {
            center,
            half,
            yaw,
            round,
        }
    }

    fn close(a: Vector, b: Vector) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01)
    }

    #[test]
    fn leaves_through_the_nearest_side() {
        let floor = shape([0.0, 100.0, 0.0], [200.0, 10.0, 200.0], 0.0, false);
        let crate_ = shape([0.0, 75.0, 0.0], [20.0, 20.0, 20.0], 0.0, false);
        let ball = shape([0.0, 75.0, 0.0], [20.0; 3], 0.0, true);
        for thing in [crate_, ball] {
            let out = push_out(&thing, &floor).unwrap();
            assert!(close(out, [0.0, -5.0, 0.0]), "{out:?}");
        }
        assert_eq!(
            push_out(&ball, &shape([50.0, 75.0, 0.0], [20.0; 3], 0.0, true)),
            None
        );
    }

    #[test]
    fn a_turned_wall_pushes_at_an_angle() {
        let wall = shape([0.0; 3], [100.0, 50.0, 10.0], 45.0, false);
        // On the diagonal the wall runs along, just off its face.
        let ball = shape([-10.0, 0.0, 10.0], [20.0; 3], 0.0, true);
        let out = push_out(&ball, &wall).unwrap();
        assert!(out[0] < -0.1 && out[2] > 0.1, "{out:?}");
        assert!((out[0] + out[2]).abs() < 0.01, "{out:?}");
        // Inside the box around the turned wall, but clear of the wall itself.
        let corner = shape([50.0, 0.0, -50.0], [10.0; 3], 0.0, false);
        assert_eq!(push_out(&corner, &wall), None);
    }
}
