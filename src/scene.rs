//! Scene model: a tree of 2D nodes saved as TOML in `scenes/main.scene`.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

/// Name of the scene a game starts in.
pub const MAIN_SCENE: &str = "main";
pub const SCENE_EXTENSION: &str = ".scene";

/// Scene names are used as file names, so they stay plain.
pub fn valid_scene_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

/// Where a scene of the project in `dir` is stored.
pub fn scene_path(dir: &Path, name: &str) -> PathBuf {
    dir.join("scenes").join(format!("{name}{SCENE_EXTENSION}"))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// Groups other nodes and draws nothing.
    Empty,
    #[default]
    Rectangle,
    Circle,
    Text,
    /// An image from `assets/`.
    Sprite,
    /// Shapes of 3D scenes.
    Cylinder,
    Cone,
    Torus,
    /// A 3D model from `assets/`.
    Model,
    /// Lights what is around it in a 3D scene.
    Light,
    /// What a 3D game is seen through.
    Camera,
    /// The nodes of another scene, used again.
    Instance,
    /// Throws out small pieces: fire, sparks, snow.
    Particles,
}

impl Kind {
    /// Nodes that are never drawn nor touched.
    pub fn is_helper(self) -> bool {
        matches!(
            self,
            Self::Empty | Self::Light | Self::Camera | Self::Instance | Self::Particles
        )
    }

    /// Nodes with a surface in a 3D scene.
    pub fn is_shape(self) -> bool {
        !self.is_helper() && self != Self::Text
    }
}

/// How a node behaves while the game runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Body {
    /// Only drawn.
    #[default]
    None,
    /// Solid and never moves.
    Static,
    /// Falls and collides with static bodies.
    Dynamic,
    /// A dynamic body moved with the keyboard or touch buttons.
    Player,
    /// A player that moves in four directions, without gravity.
    TopDown,
    /// Falls, bounces, is pushed by players and knocks into other bodies.
    Rigid,
    /// Nothing bumps into it, but scripts can tell when something is inside.
    Area,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Node {
    pub id: u64,
    pub parent: Option<u64>,
    pub name: String,
    pub kind: Kind,
    /// Position relative to the parent.
    pub x: f32,
    pub y: f32,
    /// Distance away from the viewer, used by 3D scenes.
    pub z: f32,
    /// Degrees, clockwise.
    pub rotation: f32,
    /// Degrees a camera looks down.
    pub pitch: f32,
    pub scale: f32,
    pub width: f32,
    pub height: f32,
    /// Size along z, used by 3D scenes.
    pub depth: f32,
    pub color: [u8; 3],
    pub text: String,
    pub visible: bool,
    pub body: Body,
    /// File name inside `scripts/`, empty for none.
    pub script: String,
    /// File name inside `assets/`, used by sprites.
    pub image: String,
    /// File name inside `assets/`, used by models.
    pub model: String,
    /// Animation of the model that is playing, empty for none.
    pub clip: String,
    /// Stays in place on the screen, for scores and messages.
    pub hud: bool,
    /// Pictures side by side in the image of an animated sprite.
    pub frames: u32,
    /// How many of them are shown per second.
    pub fps: f32,
    /// The game camera follows this node.
    pub follow: bool,
    /// How much the surface looks like metal, from 0 to 1.
    pub metallic: f32,
    /// From 0, a mirror, to 1, completely matte.
    pub roughness: f32,
    /// Light the surface gives off on its own.
    pub emission: f32,
    /// Strength of a light.
    pub energy: f32,
    /// How far a light reaches.
    pub range: f32,
    /// Degrees a camera sees from top to bottom.
    pub fov: f32,
    /// How much of its speed a rigid body keeps after a hit, from 0 to 1.
    pub bounce: f32,
    /// Scene an instance shows.
    pub instance: String,
    /// How many particles there are at once.
    pub amount: u32,
    /// Seconds each particle lasts.
    pub lifetime: f32,
    /// How fast particles leave.
    pub speed: f32,
    /// Degrees they may stray from straight up.
    pub spread: f32,
    /// How much particles are pulled down.
    pub gravity: f32,
    /// Whether the animation starts again when it ends.
    pub repeat: bool,
    /// Moments of the animation, in order. Keep it last: it is saved as tables.
    pub keys: Vec<Key>,
}

/// Where a node is at one moment of its animation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Key {
    pub time: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rotation: f32,
    pub scale: f32,
}

impl Default for Node {
    fn default() -> Self {
        Self {
            id: 0,
            parent: None,
            name: String::new(),
            kind: Kind::default(),
            x: 0.0,
            y: 0.0,
            z: 0.0,
            rotation: 0.0,
            pitch: 0.0,
            scale: 1.0,
            width: 100.0,
            height: 100.0,
            depth: 100.0,
            color: [255, 193, 37],
            text: "Spark".into(),
            visible: true,
            body: Body::None,
            script: String::new(),
            image: String::new(),
            model: String::new(),
            clip: String::new(),
            hud: false,
            frames: 1,
            fps: 8.0,
            follow: false,
            metallic: 0.0,
            roughness: 0.5,
            emission: 0.0,
            energy: 1.0,
            range: 500.0,
            fov: 50.0,
            bounce: 0.4,
            instance: String::new(),
            amount: 40,
            lifetime: 1.5,
            speed: 160.0,
            spread: 30.0,
            gravity: 200.0,
            repeat: true,
            keys: Vec::new(),
        }
    }
}

impl Node {
    /// Stores where the node is now as the moment `time` of its animation.
    pub fn add_key(&mut self, time: f32) {
        let key = Key {
            time: time.max(0.0),
            x: self.x,
            y: self.y,
            z: self.z,
            rotation: self.rotation,
            scale: self.scale,
        };
        self.keys.retain(|k| (k.time - key.time).abs() > 0.001);
        self.keys.push(key);
        self.keys.sort_by(|a, b| a.time.total_cmp(&b.time));
    }

    /// Puts the node where its animation has it `time` seconds in.
    pub fn animate(&mut self, time: f32) {
        let (Some(first), Some(last)) = (self.keys.first(), self.keys.last()) else {
            return;
        };
        let time = if self.repeat && last.time > 0.0 {
            time.rem_euclid(last.time)
        } else {
            time
        };
        let next = self.keys.iter().position(|k| k.time >= time);
        let (from, to) = match next {
            Some(0) => (first, first),
            Some(i) => (&self.keys[i - 1], &self.keys[i]),
            None => (last, last),
        };
        let span = to.time - from.time;
        let part = if span > 0.0 {
            (time - from.time) / span
        } else {
            0.0
        };
        let mix = |a: f32, b: f32| a + (b - a) * part;
        let key = Key {
            time,
            x: mix(from.x, to.x),
            y: mix(from.y, to.y),
            z: mix(from.z, to.z),
            rotation: mix(from.rotation, to.rotation),
            scale: mix(from.scale, to.scale),
        };
        (self.x, self.y, self.z) = (key.x, key.y, key.z);
        (self.rotation, self.scale) = (key.rotation, key.scale);
    }

    /// Which picture of an animated sprite shows `time` seconds in, and how
    /// many there are.
    pub fn frame(&self, time: f32) -> (u32, u32) {
        let frames = self.frames.clamp(1, 256);
        let passed = (time * self.fps.clamp(0.0, 120.0)).max(0.0) as u64;
        ((passed % u64::from(frames)) as u32, frames)
    }
}

/// Position, rotation and scale in scene space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub x: f32,
    pub y: f32,
    pub rotation: f32,
    pub scale: f32,
}

impl Transform {
    pub const IDENTITY: Self = Self {
        x: 0.0,
        y: 0.0,
        rotation: 0.0,
        scale: 1.0,
    };

    /// Maps a point from local space to the parent space of this transform.
    pub fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        let (sin, cos) = self.rotation.to_radians().sin_cos();
        let (x, y) = (x * self.scale, y * self.scale);
        (self.x + x * cos - y * sin, self.y + x * sin + y * cos)
    }

    /// Inverse of [`Self::apply`].
    pub fn unapply(&self, x: f32, y: f32) -> (f32, f32) {
        let (sin, cos) = self.rotation.to_radians().sin_cos();
        let (x, y) = (x - self.x, y - self.y);
        let scale = if self.scale.abs() < 1e-4 {
            1e-4
        } else {
            self.scale
        };
        ((x * cos + y * sin) / scale, (y * cos - x * sin) / scale)
    }

    fn then(&self, child: &Node) -> Self {
        let (x, y) = self.apply(child.x, child.y);
        Self {
            x,
            y,
            rotation: self.rotation + child.rotation,
            scale: self.scale * child.scale,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scene {
    pub nodes: Vec<Node>,
    /// Sun, sky and air of a 3D scene.
    #[serde(skip_serializing_if = "Environment::is_default")]
    pub environment: Environment,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Environment {
    /// Degrees around the vertical axis where the sun is.
    pub sun_angle: f32,
    /// Degrees the sun is above the horizon.
    pub sun_height: f32,
    pub sun_color: [u8; 3],
    pub sun_energy: f32,
    /// Strength of the light that comes from everywhere.
    pub ambient: f32,
    pub sky: [u8; 3],
    pub horizon: [u8; 3],
    pub ground: [u8; 3],
    pub fog: f32,
    /// Halo around what shines.
    pub glow: f32,
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            sun_angle: -134.0,
            sun_height: 51.0,
            sun_color: [255, 244, 227],
            sun_energy: 1.0,
            ambient: 1.0,
            sky: [45, 62, 101],
            horizon: [131, 145, 172],
            ground: [62, 61, 68],
            fog: 1.0,
            glow: 1.0,
        }
    }
}

impl Environment {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl Scene {
    pub fn get(&self, id: u64) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    pub fn children(&self, parent: Option<u64>) -> impl Iterator<Item = &Node> {
        self.nodes.iter().filter(move |n| n.parent == parent)
    }

    fn next_id(&self) -> u64 {
        self.nodes.iter().map(|n| n.id).max().unwrap_or(0) + 1
    }

    fn unique_name(&self, base: &str) -> String {
        let taken = |name: &str| self.nodes.iter().any(|n| n.name == name);
        if !taken(base) {
            return base.to_string();
        }
        (2..)
            .map(|i| format!("{base} {i}"))
            .find(|name| !taken(name))
            .unwrap_or_default()
    }

    /// Adds a copy of `node` with a fresh id and a unique name.
    pub fn add(&mut self, mut node: Node) -> u64 {
        node.id = self.next_id();
        node.name = self.unique_name(&node.name);
        let id = node.id;
        self.nodes.push(node);
        id
    }

    /// `id` and everything below it.
    pub fn subtree(&self, id: u64) -> Vec<u64> {
        let mut found = vec![id];
        let mut index = 0;
        while index < found.len() {
            let parent = found[index];
            for child in self.children(Some(parent)) {
                if !found.contains(&child.id) {
                    found.push(child.id);
                }
            }
            index += 1;
        }
        found
    }

    pub fn remove(&mut self, id: u64) {
        let gone = self.subtree(id);
        self.nodes.retain(|n| !gone.contains(&n.id));
    }

    /// Copies of a node and its children, to [`Self::paste`] later, maybe in
    /// another scene. The first one is placed where it is seen.
    pub fn copy(&self, id: u64) -> Vec<Node> {
        let ids = self.subtree(id);
        let mut copied: Vec<Node> = ids.iter().filter_map(|i| self.get(*i)).cloned().collect();
        if let Some(root) = copied.first_mut() {
            let world = self.world(id);
            (root.x, root.y) = (world.x, world.y);
            (root.rotation, root.scale) = (world.rotation, world.scale);
            root.parent = None;
        }
        copied
    }

    /// Adds copied nodes and returns the id of the first one.
    pub fn paste(&mut self, copied: &[Node]) -> Option<u64> {
        let mut map: Vec<(u64, u64)> = Vec::new();
        for original in copied {
            let mut node = original.clone();
            let new_parent = map.iter().find(|(old, _)| Some(*old) == node.parent);
            if let Some((_, new)) = new_parent {
                node.parent = Some(*new);
            } else if map.is_empty() {
                node.x += 20.0;
                node.y += 20.0;
            }
            map.push((original.id, self.add(node)));
        }
        map.first().map(|(_, new)| *new)
    }

    /// Copies a node with its children next to it and returns the new id.
    pub fn duplicate(&mut self, id: u64) -> Option<u64> {
        let parent = self.get(id)?.parent;
        let mut copied: Vec<Node> = self.copy(id);
        // A duplicate stays a sibling, in its parent's coordinates.
        let original = self.get(id)?.clone();
        if let Some(root) = copied.first_mut() {
            *root = original;
        }
        let new = self.paste(&copied)?;
        self.get_mut(new)?.parent = parent;
        Some(new)
    }

    /// Position, turn around the vertical axis and scale of a node in a 3D
    /// scene. There `rotation` turns x into z, not into y.
    pub fn world3(&self, id: u64) -> ([f32; 3], f32, f32) {
        let mut chain = Vec::new();
        let mut next = self.get(id);
        while let Some(node) = next.filter(|_| chain.len() <= self.nodes.len()) {
            chain.push(node);
            next = node.parent.and_then(|p| self.get(p));
        }
        let (mut at, mut yaw, mut scale) = ([0.0; 3], 0.0_f32, 1.0_f32);
        for node in chain.into_iter().rev() {
            let (sin, cos) = yaw.to_radians().sin_cos();
            let (x, z) = (node.x * scale, node.z * scale);
            at = [
                at[0] + x * cos - z * sin,
                at[1] + node.y * scale,
                at[2] + x * sin + z * cos,
            ];
            yaw += node.rotation;
            scale *= node.scale;
        }
        (at, yaw, scale)
    }

    /// Moves a node of a 3D scene by an offset given in scene space.
    pub fn shift3(&mut self, id: u64, by: [f32; 3]) {
        let parent = self.get(id).and_then(|n| n.parent);
        let (_, yaw, scale) = parent.map_or(([0.0; 3], 0.0, 1.0), |p| self.world3(p));
        let (sin, cos) = yaw.to_radians().sin_cos();
        let scale = scale.max(1e-4);
        if let Some(node) = self.get_mut(id) {
            node.x += (by[0] * cos + by[2] * sin) / scale;
            node.y += by[1] / scale;
            node.z += (by[2] * cos - by[0] * sin) / scale;
        }
    }

    /// Moves a node under another one, keeping it where it is on screen.
    /// Refuses to create cycles.
    pub fn reparent(&mut self, id: u64, parent: Option<u64>) -> bool {
        if parent.is_some_and(|p| self.subtree(id).contains(&p) || self.get(p).is_none()) {
            return false;
        }
        let world = self.world(id);
        let base = parent.map_or(Transform::IDENTITY, |p| self.world(p));
        let Some(node) = self.get_mut(id) else {
            return false;
        };
        node.parent = parent;
        (node.x, node.y) = base.unapply(world.x, world.y);
        node.rotation = world.rotation - base.rotation;
        node.scale = world.scale / base.scale.max(1e-4);
        true
    }

    pub fn world(&self, id: u64) -> Transform {
        let mut chain = Vec::new();
        let mut current = self.get(id);
        // The length limit protects against cycles in hand-edited files.
        while let Some(node) = current {
            if chain.len() > self.nodes.len() {
                break;
            }
            chain.push(node);
            current = node.parent.and_then(|p| self.get(p));
        }
        chain
            .iter()
            .rev()
            .fold(Transform::IDENTITY, |t, node| t.then(node))
    }

    /// Drops links that would hide nodes from the tree (missing parents, cycles).
    pub fn repair(&mut self) {
        let ids: Vec<u64> = self.nodes.iter().map(|n| n.id).collect();
        for id in ids {
            let mut seen = vec![id];
            let mut parent = self.get(id).and_then(|n| n.parent);
            while let Some(p) = parent {
                if seen.contains(&p) || self.get(p).is_none() {
                    if let Some(node) = self.get_mut(id) {
                        node.parent = None;
                    }
                    break;
                }
                seen.push(p);
                parent = self.get(p).and_then(|n| n.parent);
            }
        }
    }

    /// A missing file is an empty scene; a damaged one is an error.
    pub fn load(path: &Path) -> io::Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(err) => return Err(err),
        };
        let mut scene: Self = toml::from_str(&text).map_err(io::Error::other)?;
        scene.repair();
        Ok(scene)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(self).map_err(io::Error::other)?;
        let temp = path.with_extension("scene.tmp");
        fs::write(&temp, text)?;
        fs::rename(temp, path)
    }
}

const HISTORY_LIMIT: usize = 100;

/// Snapshot based undo and redo.
#[derive(Default)]
pub struct History {
    last: Scene,
    undo: Vec<Scene>,
    redo: Vec<Scene>,
}

impl History {
    pub fn new(scene: &Scene) -> Self {
        Self {
            last: scene.clone(),
            ..Default::default()
        }
    }

    /// Call once an edit is finished (not while dragging).
    pub fn record(&mut self, scene: &Scene) {
        if *scene != self.last {
            self.undo
                .push(std::mem::replace(&mut self.last, scene.clone()));
            if self.undo.len() > HISTORY_LIMIT {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self, scene: &mut Scene) {
        self.record(scene);
        if let Some(previous) = self.undo.pop() {
            self.redo
                .push(std::mem::replace(&mut self.last, previous.clone()));
            *scene = previous;
        }
    }

    pub fn redo(&mut self, scene: &mut Scene) {
        if let Some(next) = self.redo.pop() {
            self.undo
                .push(std::mem::replace(&mut self.last, next.clone()));
            *scene = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(name: &str, x: f32, parent: Option<u64>) -> Node {
        Node {
            name: name.into(),
            x,
            parent,
            ..Default::default()
        }
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.001
    }

    #[test]
    fn animations_are_saved_and_loop() {
        let mut node = Node::default();
        node.add_key(0.0);
        node.x = 100.0;
        node.add_key(2.0);
        node.animate(3.0);
        assert_eq!(node.x, 50.0);
        node.repeat = false;
        node.animate(3.0);
        assert_eq!(node.x, 100.0);
        let mut scene = Scene::default();
        scene.add(node);
        scene.environment.fog = 2.0;
        let text = toml::to_string_pretty(&scene).unwrap();
        assert_eq!(toml::from_str::<Scene>(&text).unwrap(), scene);
    }

    #[test]
    fn children_follow_parent_transform() {
        let mut scene = Scene::default();
        let mut root = node("root", 10.0, None);
        root.rotation = 90.0;
        root.scale = 2.0;
        let root = scene.add(root);
        let child = scene.add(node("child", 5.0, Some(root)));
        let world = scene.world(child);
        assert!(close(world.x, 10.0) && close(world.y, 10.0));
        let (x, y) = world.unapply(world.apply(3.0, 4.0).0, world.apply(3.0, 4.0).1);
        assert!(close(x, 3.0) && close(y, 4.0));
    }

    #[test]
    fn remove_duplicate_and_reparent() {
        let mut scene = Scene::default();
        let a = scene.add(node("a", 100.0, None));
        let b = scene.add(node("a", 5.0, Some(a)));
        assert_eq!(scene.get(b).unwrap().name, "a 2");
        let copy = scene.duplicate(a).unwrap();
        assert_eq!(scene.nodes.len(), 4);
        assert_eq!(scene.children(Some(copy)).count(), 1);
        assert!(!scene.reparent(a, Some(b)), "cycle");
        assert!(scene.reparent(b, None));
        assert!(close(scene.get(b).unwrap().x, 105.0));
        scene.remove(a);
        assert_eq!(scene.nodes.len(), 3);
    }

    #[test]
    fn pastes_into_another_scene_where_it_was_seen() {
        let mut scene = Scene::default();
        let parent = scene.add(node("Parent", 100.0, None));
        let child = scene.add(node("Child", 10.0, Some(parent)));
        scene.add(node("Grandchild", 5.0, Some(child)));
        let copied = scene.copy(child);

        let mut other = Scene::default();
        let pasted = other.paste(&copied).unwrap();
        assert_eq!(other.nodes.len(), 2);
        assert_eq!(other.get(pasted).unwrap().parent, None);
        assert!(close(other.world(pasted).x, 130.0));
        assert_eq!(other.children(Some(pasted)).count(), 1);
    }

    #[test]
    fn sprites_cycle_through_their_frames() {
        let mut sprite = node("Hero", 0.0, None);
        assert_eq!(sprite.frame(10.0), (0, 1));
        (sprite.frames, sprite.fps) = (4, 10.0);
        assert_eq!(sprite.frame(0.25), (2, 4));
        assert_eq!(sprite.frame(0.45), (0, 4));
        sprite.frames = 0;
        assert_eq!(sprite.frame(1.0), (0, 1));
    }

    #[test]
    fn repairs_cycles_and_round_trips() {
        let mut scene = Scene::default();
        let a = scene.add(node("a", 0.0, None));
        let b = scene.add(node("b", 0.0, Some(a)));
        scene.get_mut(a).unwrap().parent = Some(b);
        scene.repair();
        assert_eq!(scene.children(None).count(), 1);
        let path =
            std::env::temp_dir().join(format!("spark-scene-{}/main.scene", std::process::id()));
        scene.save(&path).unwrap();
        assert_eq!(Scene::load(&path).unwrap(), scene);
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn undo_and_redo() {
        let mut scene = Scene::default();
        let mut history = History::new(&scene);
        scene.add(node("a", 0.0, None));
        history.record(&scene);
        history.undo(&mut scene);
        assert!(scene.nodes.is_empty());
        history.redo(&mut scene);
        assert_eq!(scene.nodes.len(), 1);
        assert!(!history.can_redo());
    }
}
