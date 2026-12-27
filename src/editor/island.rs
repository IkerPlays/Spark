//! The game a new 3D project starts with: collect the five rings. It uses the
//! camera, lights, physics, particles, animations, signals and instances, so
//! that there is an example of each to look at and change.

use crate::scene::{Body, Kind, Node, Scene};

/// Name of the scene each tree is an instance of.
pub const TREE: &str = "tree";

pub const SCRIPTS: [(&str, &str); 3] = [
    (
        "ring.rhai",
        r#"// Each ring turns, and tells the others when the player takes it.
rotation += 120.0 * dt;
if touching.contains("Player") {
    sound = "coin.wav";
    emit = "ring";
    destroy = true;
}
"#,
    ),
    (
        "score.rhai",
        r#"// Counts the rings by listening for their signal.
if !("rings" in state) {
    state.rings = 0;
}
if signals.contains("ring") {
    state.rings += 1;
}
text = if state.rings < 5 { "Rings " + state.rings + " / 5" } else { "You win!" };
"#,
    ),
    (
        "lamp.rhai",
        "// A light that flickers like a fire.\nstate.t = if \"t\" in state { state.t + dt } else { 0.0 };\ny = 30.0 + sin(state.t * 11.0) * 4.0 + sin(state.t * 17.0) * 3.0;\n",
    ),
];

fn shape(kind: Kind, name: &str, at: [f32; 3], size: [f32; 3], color: [u8; 3]) -> Node {
    Node {
        kind,
        name: name.into(),
        x: at[0],
        y: at[1],
        z: at[2],
        width: size[0],
        height: size[1],
        depth: size[2],
        color,
        ..Default::default()
    }
}

pub fn tree() -> Scene {
    let mut scene = Scene::default();
    scene.add(Node {
        body: Body::Static,
        ..shape(
            Kind::Cylinder,
            "Trunk",
            [0.0, 45.0, 0.0],
            [28.0, 90.0, 28.0],
            [138, 94, 62],
        )
    });
    for (name, height, width) in [("Leaves", -30.0, 130.0), ("Top", -85.0, 92.0)] {
        scene.add(Node {
            roughness: 0.85,
            ..shape(
                Kind::Cone,
                name,
                [0.0, height, 0.0],
                [width, 100.0, width],
                [72, 160, 92],
            )
        });
    }
    scene
}

pub fn scene() -> Scene {
    let mut scene = Scene::default();
    scene.add(Node {
        body: Body::Static,
        roughness: 0.9,
        ..shape(
            Kind::Rectangle,
            "Ground",
            [0.0, 100.0, 0.0],
            [1400.0, 20.0, 1400.0],
            [112, 156, 100],
        )
    });
    let player = scene.add(Node {
        body: Body::Player,
        follow: true,
        ..shape(
            Kind::Cylinder,
            "Player",
            [0.0, 40.0, -200.0],
            [50.0, 80.0, 50.0],
            [255, 193, 37],
        )
    });
    scene.add(Node {
        parent: Some(player),
        kind: Kind::Camera,
        name: "Camera".into(),
        y: -320.0,
        z: -620.0,
        pitch: 27.0,
        ..Default::default()
    });
    // The score stays at the top of the screen.
    scene.add(Node {
        script: SCRIPTS[1].0.into(),
        text: "Rings 0 / 5".into(),
        hud: true,
        ..shape(
            Kind::Text,
            "Score",
            [0.0, -300.0, 0.0],
            [100.0, 44.0, 100.0],
            [255, 255, 255],
        )
    });

    let rings = [
        [-300.0, 50.0, -60.0],
        [280.0, 50.0, -180.0],
        [330.0, 50.0, 260.0],
        [-260.0, 50.0, 300.0],
        // The last one is up on the step.
        [0.0, -50.0, 330.0],
    ];
    for at in rings {
        scene.add(Node {
            script: SCRIPTS[0].0.into(),
            metallic: 0.8,
            roughness: 0.25,
            emission: 0.15,
            ..shape(Kind::Torus, "Ring", at, [56.0, 16.0, 56.0], [255, 205, 70])
        });
    }
    for (name, y, z, height) in [
        ("Step 1", 65.0, 210.0, 50.0),
        ("Step 2", 40.0, 330.0, 100.0),
    ] {
        scene.add(Node {
            body: Body::Static,
            ..shape(
                Kind::Rectangle,
                name,
                [0.0, y, z],
                [180.0, height, 120.0],
                [150, 140, 160],
            )
        });
    }
    for (name, x, z, color) in [
        ("Ball", -110.0, 40.0, [235, 90, 90]),
        ("Ball", 130.0, 70.0, [90, 160, 240]),
    ] {
        scene.add(Node {
            body: Body::Rigid,
            bounce: 0.6,
            roughness: 0.2,
            ..shape(Kind::Circle, name, [x, -60.0, z], [60.0; 3], color)
        });
    }
    for (x, z) in [
        (-480.0, 120.0),
        (-420.0, 420.0),
        (470.0, 60.0),
        (430.0, 430.0),
        (-520.0, -260.0),
    ] {
        scene.add(Node {
            kind: Kind::Instance,
            name: "Tree".into(),
            instance: TREE.into(),
            x,
            z,
            ..Default::default()
        });
    }

    // A camp fire: logs, flames and the light they give.
    let fire = [-200.0, 78.0, -200.0];
    scene.add(Node {
        body: Body::Static,
        ..shape(
            Kind::Cylinder,
            "Logs",
            [fire[0], 82.0, fire[2]],
            [70.0, 16.0, 70.0],
            [90, 62, 44],
        )
    });
    scene.add(Node {
        kind: Kind::Particles,
        name: "Flames".into(),
        x: fire[0],
        y: 72.0,
        z: fire[2],
        width: 16.0,
        amount: 70,
        lifetime: 0.9,
        speed: 90.0,
        spread: 18.0,
        gravity: -60.0,
        color: [255, 140, 40],
        ..Default::default()
    });
    scene.add(Node {
        kind: Kind::Light,
        name: "Fire light".into(),
        script: SCRIPTS[2].0.into(),
        x: fire[0],
        y: 30.0,
        z: fire[2],
        color: [255, 150, 60],
        energy: 1.8,
        range: 380.0,
        ..Default::default()
    });

    // A floating crystal that goes up and down on its own.
    let mut crystal = Node {
        metallic: 0.3,
        roughness: 0.1,
        emission: 0.5,
        ..shape(
            Kind::Circle,
            "Crystal",
            [200.0, -40.0, 190.0],
            [44.0; 3],
            [110, 220, 255],
        )
    };
    crystal.add_key(0.0);
    crystal.y = -90.0;
    crystal.add_key(1.5);
    crystal.y = -40.0;
    crystal.add_key(3.0);
    scene.add(crystal);
    scene
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::{
        instances::Library,
        runtime::{Input, Runtime},
        scene::scene_path,
    };

    #[test]
    fn the_game_runs_and_counts_a_ring() {
        let dir = std::env::temp_dir().join(format!("spark-island-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("scenes")).unwrap();
        tree().save(&scene_path(&dir, TREE)).unwrap();
        let (mut full, _) = Library::new(&dir).expand(&scene());
        std::fs::remove_dir_all(dir).unwrap();
        // Put the player on the first ring.
        let player = full.nodes.iter_mut().find(|n| n.name == "Player").unwrap();
        (player.x, player.z) = (-300.0, -60.0);
        let sources: BTreeMap<String, String> = SCRIPTS
            .iter()
            .map(|(name, source)| (name.to_string(), source.to_string()))
            .collect();
        let mut runtime = Runtime::new(&full, &sources);
        runtime.space = true;
        for _ in 0..120 {
            runtime.update(1.0 / 60.0, Input::default());
        }
        assert!(runtime.errors.is_empty(), "{:?}", runtime.errors);
        let score = runtime.scene.nodes.iter().find(|n| n.name == "Score");
        assert_eq!(score.unwrap().text, "Rings 1 / 5");
    }
}
