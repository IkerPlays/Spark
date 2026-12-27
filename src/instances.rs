//! Scenes used inside other scenes, like a prefab: an instance node shows the
//! nodes of another scene below itself.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::SystemTime,
};

use crate::scene::{scene_path, valid_scene_name, Kind, Scene};

/// Scenes inside scenes go no deeper, which also ends loops.
const DEPTH: usize = 6;
/// Nor past this many nodes in total.
const NODES: usize = 4000;

/// Reads the scenes of a project, again only when their files change.
#[derive(Default)]
pub struct Library {
    dir: PathBuf,
    scenes: HashMap<String, (Option<SystemTime>, Option<Scene>)>,
}

impl Library {
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            scenes: HashMap::new(),
        }
    }

    fn get(&mut self, name: &str) -> Option<&Scene> {
        if !valid_scene_name(name) {
            return None;
        }
        let path = scene_path(&self.dir, name);
        let changed = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let cached = self.scenes.entry(name.to_string()).or_default();
        if cached.0 != changed || cached.1.is_none() {
            *cached = (changed, Scene::load(&path).ok());
        }
        cached.1.as_ref()
    }

    /// The scene with the contents of its instances added. Also tells, for each
    /// added node, the instance of `scene` it belongs to.
    pub fn expand(&mut self, scene: &Scene) -> (Scene, HashMap<u64, u64>) {
        let mut full = scene.clone();
        let mut owners = HashMap::new();
        let mut next = scene.nodes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
        // Instances still to fill: the node, the scene and how deep it is.
        let mut pending: Vec<(u64, String, u64, usize)> = scene
            .nodes
            .iter()
            .filter(|n| n.kind == Kind::Instance)
            .map(|n| (n.id, n.instance.clone(), n.id, 1))
            .collect();
        while let Some((parent, name, owner, depth)) = pending.pop() {
            let Some(inner) = self.get(&name) else {
                continue;
            };
            if full.nodes.len() + inner.nodes.len() > NODES {
                break;
            }
            let ids: HashMap<u64, u64> = inner.nodes.iter().map(|n| n.id).zip(next..).collect();
            next += inner.nodes.len() as u64;
            for original in &inner.nodes {
                let Some(&id) = ids.get(&original.id) else {
                    continue;
                };
                let mut node = original.clone();
                node.id = id;
                node.parent = node
                    .parent
                    .and_then(|p| ids.get(&p).copied())
                    .or(Some(parent));
                if node.kind == Kind::Instance && depth < DEPTH {
                    pending.push((id, node.instance.clone(), owner, depth + 1));
                }
                owners.insert(id, owner);
                full.nodes.push(node);
            }
        }
        (full, owners)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Node;

    #[test]
    fn instances_bring_their_scene_and_loops_end() {
        let dir = std::env::temp_dir().join(format!("spark-instances-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("scenes")).unwrap();
        let mut tree = Scene::default();
        let trunk = tree.add(Node {
            y: -10.0,
            ..Default::default()
        });
        tree.add(Node {
            parent: Some(trunk),
            x: 5.0,
            ..Default::default()
        });
        // It also holds itself.
        tree.add(Node {
            kind: Kind::Instance,
            instance: "tree".into(),
            ..Default::default()
        });
        tree.save(&scene_path(&dir, "tree")).unwrap();

        let mut scene = Scene::default();
        let id = scene.add(Node {
            kind: Kind::Instance,
            instance: "tree".into(),
            x: 100.0,
            ..Default::default()
        });
        let (full, owners) = Library::new(&dir).expand(&scene);
        assert_eq!(full.nodes.len(), 1 + 3 * DEPTH);
        assert!(owners.values().all(|o| *o == id));
        let leaf = full.nodes.iter().find(|n| n.x == 5.0).unwrap();
        let world = full.world(leaf.id);
        assert_eq!((world.x, world.y), (105.0, -10.0));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
