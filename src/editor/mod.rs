//! The scene editor shown while a project is open.

mod code;
mod gizmo;
mod highlight;
mod inspector;
mod island;
mod textures;
mod tree;
mod view3d;
mod viewport;

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
};

use eframe::egui::{self, Key, Modifiers};

use crate::{
    i18n::Text,
    instances::Library,
    picker, project,
    project::{Project, Template},
    runtime::Runtime,
    scene::{
        scene_path, valid_scene_name, Body, History, Kind, Node, Scene, MAIN_SCENE, SCENE_EXTENSION,
    },
    script,
    sound::{self, Audio},
    system, theme,
    ui::motion,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Tree,
    View,
    Inspector,
}

/// What the app should do after drawing a frame of the editor.
#[derive(PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Close,
}

fn import_id() -> egui::Id {
    egui::Id::unique("import-asset")
}

/// What is being asked about the open scene or one of the files.
enum SceneDialog {
    Rename(String),
    Delete,
    /// An asset or a script, by its path inside the project.
    RenameFile(String, String),
    DeleteFile(String),
}

pub struct Editor {
    pub dir: PathBuf,
    pub project: Project,
    scene: Scene,
    saved: Scene,
    /// Name of the scene being edited.
    scene_name: String,
    history: History,
    selected: Option<u64>,
    /// Script open in the code view.
    code: Option<code::CodeFile>,
    /// The running game while in play mode.
    play: Option<Runtime>,
    camera: viewport::Camera,
    orbit: view3d::Orbit,
    textures: textures::Textures,
    audio: Audio,
    tab: Tab,
    files: Vec<String>,
    error: Option<String>,
    /// Asking whether to discard unsaved changes.
    confirm_close: bool,
    scene_dialog: Option<SceneDialog>,
    /// Copied nodes; they survive changing scene.
    clipboard: Vec<Node>,
    /// The sprite waiting for the file being imported.
    importing: Option<u64>,
    /// Scenes used by the instances of this one.
    library: Library,
    /// Names of the animations of the models looked at.
    clips: BTreeMap<String, Vec<String>>,
    /// Animations play in the editing view.
    preview: bool,
    /// Moment the next animation key is stored at.
    key_time: f32,
    quit_after_confirm: bool,
}

fn list_files(root: &Path, dir: &Path, depth: usize, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if out.len() >= 500 {
            return;
        }
        let hidden = path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
        if hidden {
            continue;
        }
        let relative = path.strip_prefix(root).unwrap_or(&path).display();
        if path.is_dir() && !path.is_symlink() {
            out.push(format!("{relative}/"));
            if depth < 4 {
                list_files(root, &path, depth + 1, out);
            }
        } else {
            out.push(relative.to_string());
        }
    }
}

const STARTER_SCRIPT: (&str, &str) = (
    "coin.rhai",
    "// The coin floats and disappears when the player touches it.\ny = 170.0 + sin(time * 4.0) * 8.0;\nif touching.contains(\"Player\") {\n    sound = \"coin.wav\";\n    destroy = true;\n}\n",
);

/// Nodes a new 2D project starts with, so there is something to play with.
fn starter_scene() -> Scene {
    let mut scene = Scene::default();
    scene.add(Node {
        name: "Player".into(),
        body: Body::Player,
        width: 80.0,
        height: 80.0,
        y: -40.0,
        ..Default::default()
    });
    scene.add(Node {
        name: "Coin".into(),
        kind: Kind::Circle,
        script: STARTER_SCRIPT.0.into(),
        width: 40.0,
        x: 220.0,
        y: 170.0,
        color: [255, 255, 255],
        ..Default::default()
    });
    scene.add(Node {
        name: "Ground".into(),
        body: Body::Static,
        width: 720.0,
        height: 40.0,
        y: 220.0,
        color: [90, 96, 130],
        ..Default::default()
    });
    scene
}

const TOP_DOWN_SCRIPT: (&str, &str) = (
    "gem.rhai",
    "// The gem spins and disappears when the player touches it.\nrotation += 120.0 * dt;\nif touching.contains(\"Player\") {\n    sound = \"coin.wav\";\n    destroy = true;\n}\n",
);

/// A walled room seen from above, with a player and something to pick up.
fn top_down_scene() -> Scene {
    let mut scene = Scene::default();
    scene.add(Node {
        name: "Player".into(),
        body: Body::TopDown,
        width: 60.0,
        height: 60.0,
        x: -200.0,
        ..Default::default()
    });
    scene.add(Node {
        name: "Gem".into(),
        script: TOP_DOWN_SCRIPT.0.into(),
        width: 34.0,
        height: 34.0,
        x: 200.0,
        color: [120, 220, 255],
        ..Default::default()
    });
    for (name, x, y, width, height) in [
        ("Wall top", 0.0, -250.0, 760.0, 20.0),
        ("Wall bottom", 0.0, 250.0, 760.0, 20.0),
        ("Wall left", -370.0, 0.0, 20.0, 480.0),
        ("Wall right", 370.0, 0.0, 20.0, 480.0),
        ("Block", 0.0, 40.0, 40.0, 200.0),
    ] {
        scene.add(Node {
            name: name.into(),
            body: Body::Static,
            x,
            y,
            width,
            height,
            color: [90, 96, 130],
            ..Default::default()
        });
    }
    scene
}

/// A project running on its own, as an exported game does.
pub struct Game {
    runtime: Runtime,
    textures: textures::Textures,
    audio: Audio,
    dir: PathBuf,
}

impl Game {
    pub fn load(dir: PathBuf) -> Result<Self, String> {
        let space = crate::project::load(&dir).is_ok_and(|p| p.template == Template::Game3D);
        let runtime = load_level(&dir, MAIN_SCENE, space)?;
        Ok(Self {
            runtime,
            textures: Default::default(),
            audio: Default::default(),
            dir,
        })
    }

    pub fn show(&mut self, ui: &mut egui::Ui, text: &Text) {
        if self.runtime.space {
            view3d::play(&mut self.runtime, &mut self.textures, &self.dir, ui, text);
        } else {
            viewport::play(&mut self.runtime, &mut self.textures, &self.dir, ui, text);
        }
        play_sounds(&mut self.runtime, &mut self.audio, &self.dir);
        if let Some(name) = self.runtime.next_scene.take() {
            match load_level(&self.dir, &name, self.runtime.space) {
                Ok(runtime) => self.runtime = runtime,
                Err(err) => self.runtime.errors.push(err),
            }
        }
    }
}

/// Plays what the scripts asked for and reports files that fail.
fn play_sounds(runtime: &mut Runtime, audio: &mut Audio, dir: &Path) {
    if let Some(name) = runtime.music.take() {
        if let Err(err) = audio.music(dir, &name) {
            runtime.errors.push(err);
        }
    }
    for name in std::mem::take(&mut runtime.sounds) {
        if let Err(err) = audio.play(dir, &name) {
            if !runtime.errors.contains(&err) {
                runtime.errors.push(err);
            }
        }
    }
}

/// Starts the saved scene called `name`.
fn load_level(dir: &Path, name: &str, space: bool) -> Result<Runtime, String> {
    let path = scene_path(dir, name);
    if !valid_scene_name(name) || !path.is_file() {
        return Err(format!("scene not found: {name}"));
    }
    let scene = Scene::load(&path).map_err(|e| format!("{name}: {e}"))?;
    let (scene, _) = Library::new(dir).expand(&scene);
    let mut runtime = Runtime::new(&scene, &script_sources(dir, &scene));
    runtime.space = space;
    Ok(runtime)
}

/// Text of every script the scene uses, as saved on disk.
fn script_sources(dir: &Path, scene: &Scene) -> BTreeMap<String, String> {
    scene
        .nodes
        .iter()
        .filter(|n| script::valid_name(&n.script))
        .filter_map(|n| Some((n.script.clone(), code::read(dir, &n.script).ok()?)))
        .collect()
}

/// The scene view, or the code view when a script is open.
fn central(editor: &mut Editor, ui: &mut egui::Ui, text: &Text) {
    let script = editor.code.as_ref().map(|c| c.name.as_str());
    motion::enter(ui, ("editor", &editor.scene_name, script));
    if editor.code.is_some() {
        code::show(editor, ui, text);
    } else {
        if editor.is_3d() {
            view3d::show(editor, ui);
        } else {
            viewport::show(editor, ui);
        }
    }
}

impl Editor {
    pub fn open(dir: PathBuf, project: Project) -> Self {
        let path = scene_path(&dir, MAIN_SCENE);
        let is_new = !path.exists();
        let (mut scene, mut error) = match Scene::load(&path) {
            Ok(scene) => (scene, None),
            Err(err) => (Scene::default(), Some(format!("{MAIN_SCENE}: {err}"))),
        };
        let starter = match project.template {
            Template::Game2D => Some((starter_scene(), vec![STARTER_SCRIPT])),
            Template::TopDown => Some((top_down_scene(), vec![TOP_DOWN_SCRIPT])),
            Template::Game3D => Some((island::scene(), island::SCRIPTS.to_vec())),
            Template::Empty => None,
        };
        if let Some((nodes, scripts)) = starter.filter(|_| is_new) {
            scene = nodes;
            for (name, source) in scripts {
                let script = dir.join("scripts").join(name);
                if !script.exists() {
                    let written = std::fs::create_dir_all(dir.join("scripts"))
                        .and_then(|()| std::fs::write(script, source));
                    if let Err(err) = written {
                        error = Some(err.to_string());
                    }
                }
            }
            let tree = scene_path(&dir, island::TREE);
            if project.template == Template::Game3D && !tree.exists() {
                if let Err(err) = island::tree().save(&tree) {
                    error = Some(err.to_string());
                }
            }
            let chime = dir.join("assets").join("coin.wav");
            if !chime.exists() {
                let written = std::fs::create_dir_all(dir.join("assets"))
                    .and_then(|()| std::fs::write(chime, sound::chime()));
                if let Err(err) = written {
                    error = Some(err.to_string());
                }
            }
            if let Err(err) = scene.save(&path) {
                error = Some(err.to_string());
            }
        }
        let mut editor = Self {
            history: History::new(&scene),
            scene_name: MAIN_SCENE.into(),
            saved: scene.clone(),
            selected: None,
            code: None,
            play: None,
            camera: viewport::Camera::default(),
            orbit: Default::default(),
            textures: Default::default(),
            audio: Default::default(),
            tab: Tab::View,
            files: Vec::new(),
            error,
            confirm_close: false,
            scene_dialog: None,
            clipboard: Vec::new(),
            importing: None,
            library: Library::new(&dir),
            preview: false,
            clips: BTreeMap::new(),
            key_time: 0.0,
            quit_after_confirm: false,
            scene,
            dir,
            project,
        };
        editor.refresh_files();
        editor
    }

    fn refresh_files(&mut self) {
        self.clips.clear();
        self.files.clear();
        list_files(&self.dir, &self.dir, 0, &mut self.files);
        self.textures.clear();
        self.audio = Default::default();
    }

    pub fn dirty(&self) -> bool {
        self.scene != self.saved || self.code.as_ref().is_some_and(|c| c.dirty())
    }

    fn save(&mut self) {
        if let Some(code) = &mut self.code {
            if let Err(err) = code.save(&self.dir) {
                self.error = Some(err.to_string());
                return;
            }
        }
        match self.scene.save(&scene_path(&self.dir, &self.scene_name)) {
            Ok(()) => {
                self.saved = self.scene.clone();
                self.error = None;
                self.refresh_files();
            }
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    /// Names of the project's scenes.
    fn scenes(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .files
            .iter()
            .filter_map(|f| {
                f.strip_prefix("scenes/")
                    .or_else(|| f.strip_prefix("scenes\\"))
            })
            .filter_map(|f| f.strip_suffix(SCENE_EXTENSION))
            .filter(|f| valid_scene_name(f))
            .map(str::to_string)
            .collect();
        if !names.contains(&self.scene_name) {
            names.push(self.scene_name.clone());
        }
        names
    }

    /// Saves the current scene and edits another one.
    fn open_scene(&mut self, name: &str) {
        self.save();
        if !self.dirty() {
            self.open_scene_without_saving(name);
        }
    }

    fn open_scene_without_saving(&mut self, name: &str) {
        match Scene::load(&scene_path(&self.dir, name)) {
            Ok(scene) => {
                self.history = History::new(&scene);
                self.saved = scene.clone();
                self.scene = scene;
                self.scene_name = name.into();
                self.selected = None;
                self.code = None;
                self.camera = viewport::Camera::default();
                self.refresh_files();
            }
            Err(err) => self.error = Some(format!("{name}: {err}")),
        }
    }

    /// Creates an empty scene with the next free name and opens it.
    fn new_scene(&mut self) {
        let Some(name) = (2..1000)
            .map(|n| format!("level{n}"))
            .find(|name| !scene_path(&self.dir, name).exists())
        else {
            return;
        };
        match Scene::default().save(&scene_path(&self.dir, &name)) {
            Ok(()) => self.open_scene(&name),
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    /// Copies the open scene, as it is now, and edits the copy.
    fn duplicate_scene(&mut self) {
        let Some(name) = (2..1000)
            .map(|n| format!("{}_{n}", self.scene_name))
            .find(|name| !scene_path(&self.dir, name).exists())
        else {
            return;
        };
        if !valid_scene_name(&name) {
            return;
        }
        match self.scene.save(&scene_path(&self.dir, &name)) {
            Ok(()) => self.open_scene(&name),
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    /// Renames the open scene. The main scene keeps its name.
    fn rename_scene(&mut self, name: &str) -> bool {
        let target = scene_path(&self.dir, name);
        if self.scene_name == MAIN_SCENE || !valid_scene_name(name) || target.exists() {
            return false;
        }
        self.save();
        if self.dirty() {
            return false;
        }
        match std::fs::rename(scene_path(&self.dir, &self.scene_name), target) {
            Ok(()) => {
                let old = std::mem::replace(&mut self.scene_name, name.into());
                if let Err(err) = project::rename_instances(&self.dir, &old, name) {
                    self.error = Some(format!("{err:?}"));
                }
                // The open scene may hold instances too.
                self.open_scene_without_saving(name);
                self.refresh_files();
                true
            }
            Err(err) => {
                self.error = Some(err.to_string());
                false
            }
        }
    }

    /// Deletes the open scene and goes back to the main one.
    fn delete_scene(&mut self) {
        if self.scene_name == MAIN_SCENE {
            return;
        }
        if let Err(err) = std::fs::remove_file(scene_path(&self.dir, &self.scene_name)) {
            self.error = Some(err.to_string());
            return;
        }
        // Nothing of the deleted scene is left to save.
        self.saved = self.scene.clone();
        self.open_scene_without_saving(MAIN_SCENE);
    }

    fn scene_dialog(&mut self, ctx: &egui::Context, text: &Text) {
        let Some(dialog) = &mut self.scene_dialog else {
            return;
        };
        let (mut accept, mut cancel) = (false, false);
        let shown = egui::Modal::new(egui::Id::unique("scene-dialog")).show(ctx, |ui| {
            let (label, ready) = match dialog {
                SceneDialog::Rename(name) => {
                    ui.label(theme::title(text.scene, 14.0));
                    ui.text_edit_singleline(name);
                    (text.rename, valid_scene_name(name))
                }
                SceneDialog::Delete => {
                    ui.label(text.delete_scene_question);
                    ui.weak(&self.scene_name);
                    (text.delete, true)
                }
                SceneDialog::RenameFile(file, name) => {
                    ui.label(theme::title(text.rename, 14.0));
                    ui.weak(file.as_str());
                    ui.text_edit_singleline(name);
                    (text.rename, !name.trim().is_empty())
                }
                SceneDialog::DeleteFile(file) => {
                    ui.label(text.delete_file_question);
                    ui.weak(file.as_str());
                    (text.delete, true)
                }
            };
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                accept = ui.add_enabled(ready, theme::primary(label)).clicked();
                cancel = ui.button(text.cancel).clicked();
            });
        });
        if accept {
            match self.scene_dialog.take() {
                // A taken name keeps the dialog open.
                Some(SceneDialog::Rename(name)) => {
                    if !self.rename_scene(&name) {
                        self.scene_dialog = Some(SceneDialog::Rename(name));
                    }
                }
                Some(SceneDialog::Delete) => self.delete_scene(),
                Some(SceneDialog::RenameFile(file, name)) => {
                    if !self.rename_file(&file, name.trim()) {
                        self.scene_dialog = Some(SceneDialog::RenameFile(file, name));
                    }
                }
                Some(SceneDialog::DeleteFile(file)) => self.delete_file(&file),
                None => {}
            }
        } else if cancel || shown.should_close() {
            self.scene_dialog = None;
        }
    }

    /// Whether `file` is the script open in the code view.
    fn editing(&self, file: &str) -> bool {
        let script = project::managed_file(file).filter(|f| f.0 == "scripts");
        script.is_some_and(|(_, name)| self.code.as_ref().is_some_and(|c| c.name == name))
    }

    fn rename_file(&mut self, file: &str, name: &str) -> bool {
        // Scenes are rewritten on disk, so nothing may be left unsaved.
        self.save();
        if self.dirty() {
            return false;
        }
        let editing = self.editing(file);
        if project::rename_file(&self.dir, file, name).is_err() {
            return false;
        }
        if editing {
            self.code = None;
        }
        let scene = self.scene_name.clone();
        self.open_scene_without_saving(&scene);
        true
    }

    fn delete_file(&mut self, file: &str) {
        if self.editing(file) {
            self.code = None;
        }
        match project::delete_file(&self.dir, file) {
            Ok(()) => self.error = None,
            Err(err) => self.error = Some(format!("{file}: {err:?}")),
        }
        self.refresh_files();
    }

    /// Plays the scene a script asked for.
    fn change_level(&mut self) {
        let Some(name) = self.play.as_mut().and_then(|p| p.next_scene.take()) else {
            return;
        };
        // The scene being edited is played with its unsaved changes.
        let next = if name == self.scene_name {
            Ok(self.runtime())
        } else {
            load_level(&self.dir, &name, self.is_3d())
        };
        match next {
            Ok(runtime) => self.play = Some(runtime),
            Err(err) => {
                if let Some(play) = &mut self.play {
                    play.errors.push(err);
                }
            }
        }
    }

    /// Image files available to sprites.
    fn images(&self) -> Vec<String> {
        self.files
            .iter()
            .filter_map(|f| {
                f.strip_prefix("assets/")
                    .or_else(|| f.strip_prefix("assets\\"))
            })
            .filter(|f| textures::valid_name(f))
            .map(str::to_string)
            .collect()
    }

    /// Asks for a file to copy into `assets/`. With `sprite`, that node then
    /// shows it.
    /// The scene as it is drawn: instances filled in and, while previewing,
    /// animations playing. Also tells which instance brought each node.
    fn shown(&mut self, time: f32) -> (Scene, HashMap<u64, u64>) {
        let (mut shown, owners) = self.library.expand(&self.scene);
        if self.preview {
            shown.nodes.iter_mut().for_each(|n| n.animate(time));
        }
        (shown, owners)
    }

    fn models(&self) -> Vec<String> {
        self.files
            .iter()
            .filter_map(|f| {
                f.strip_prefix("assets/")
                    .or_else(|| f.strip_prefix("assets\\"))
            })
            .filter(|f| crate::model::is_model(f))
            .map(str::to_string)
            .collect()
    }

    /// The animations a model file brings.
    fn clips_of(&mut self, name: &str) -> Vec<String> {
        if !crate::model::is_model(name) {
            return Vec::new();
        }
        let dir = &self.dir;
        self.clips
            .entry(name.to_string())
            .or_insert_with(|| {
                let rig = crate::model::load(&dir.join("assets").join(name)).ok();
                rig.and_then(|m| m.rig).map_or_else(Vec::new, |rig| {
                    rig.clips.into_iter().map(|c| c.name).collect()
                })
            })
            .clone()
    }

    /// Shows a model in a node, sized after the proportions of its file.
    fn use_model(&mut self, id: u64, name: String, text: &Text) {
        let size = if name.is_empty() {
            None
        } else {
            match crate::model::load(&self.dir.join("assets").join(&name)) {
                Ok(model) => Some(model.starting_size()),
                Err(why) => {
                    self.error = Some(format!("{} ({why})", text.broken_model));
                    None
                }
            }
        };
        let first = self.clips_of(&name).into_iter().next();
        if let Some(node) = self.scene.get_mut(id) {
            node.model = name;
            node.clip = first.unwrap_or_default();
            if let Some([width, height, depth]) = size {
                (node.width, node.height, node.depth) = (width, height, depth);
            }
        }
    }

    fn import(&mut self, sprite: Option<u64>) {
        self.importing = sprite;
        picker::request(import_id(), picker::Kind::Asset);
    }

    /// Picks up the answer of [`Self::import`].
    fn poll_import(&mut self, ctx: &egui::Context, text: &Text) {
        let source = match picker::poll(ctx, import_id()) {
            Some(Ok(source)) => source,
            Some(Err(picker::Problem::NeedsPermission)) => {
                self.error = Some(text.storage_permission.into());
                return;
            }
            Some(Err(_)) => {
                self.error = Some(text.unsupported_location.into());
                return;
            }
            None => return,
        };
        match project::add_asset(&self.dir, &source) {
            Ok(Some(name)) => {
                self.error = None;
                let sprite = self.importing.and_then(|id| self.scene.get_mut(id));
                let wants_model = sprite.as_ref().is_some_and(|n| n.kind == Kind::Model);
                if let Some(node) = sprite.filter(|_| textures::valid_name(&name) && !wants_model) {
                    node.image = name.clone();
                }
                self.refresh_files();
                let model = self
                    .importing
                    .filter(|_| wants_model && crate::model::is_model(&name));
                if let Some(id) = model {
                    self.use_model(id, name, text);
                }
            }
            Ok(None) => self.error = Some(text.unsupported_file.into()),
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    fn add(&mut self, kind: Kind, name: &str) {
        let (x, y) = self.camera.center;
        let mut node = Node {
            kind,
            name: name.into(),
            x: x.round(),
            y: y.round(),
            ..Default::default()
        };
        match kind {
            // White leaves the colours of a model as they are.
            Kind::Model => node.color = [255; 3],
            Kind::Light => {
                node.color = [255; 3];
                node.y -= 150.0;
            }
            Kind::Particles => node.width = if self.is_3d() { 14.0 } else { 10.0 },
            Kind::Camera => {
                (node.y, node.z) = (node.y - 250.0, -600.0);
                node.pitch = 20.0;
            }
            _ => {}
        }
        // New nodes become children of the selected group.
        if let Some(parent) = self.selected {
            if self
                .scene
                .get(parent)
                .is_some_and(|n| n.kind == Kind::Empty)
            {
                node.parent = Some(parent);
                (node.x, node.y) = self.scene.world(parent).unapply(node.x, node.y);
            }
        }
        self.selected = Some(self.scene.add(node));
    }

    fn delete_selected(&mut self) {
        if let Some(id) = self.selected.take() {
            self.scene.remove(id);
        }
    }

    fn copy_selected(&mut self, ctx: &egui::Context) {
        if let Some(node) = self.selected.and_then(|id| self.scene.get(id)) {
            // Keyboards only report a paste when the system clipboard has text.
            ctx.copy_text(node.name.clone());
            self.clipboard = self.scene.copy(node.id);
        }
    }

    fn paste(&mut self) {
        self.selected = self.scene.paste(&self.clipboard).or(self.selected);
    }

    fn duplicate_selected(&mut self) {
        if let Some(id) = self.selected {
            self.selected = self.scene.duplicate(id).or(self.selected);
        }
    }

    /// Text of every script the scene uses, including unsaved edits.
    fn script_sources(&self) -> BTreeMap<String, String> {
        let mut sources = script_sources(&self.dir, &self.scene);
        if let Some(code) = &self.code {
            sources.insert(code.name.clone(), code.text.clone());
        }
        sources
    }

    /// Opens a script in the code view, creating it if needed.
    fn open_script(&mut self, name: &str) {
        if self.code.as_ref().is_some_and(|c| c.name == name) {
            self.tab = Tab::View;
            return;
        }
        // Keep the edits of the script that was open.
        if let Some(code) = &mut self.code {
            if let Err(err) = code.save(&self.dir) {
                self.error = Some(err.to_string());
                return;
            }
        }
        match code::CodeFile::open(&self.dir, name) {
            Ok(code) => {
                self.code = Some(code);
                self.tab = Tab::View;
                self.refresh_files();
            }
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    fn is_3d(&self) -> bool {
        self.project.template == Template::Game3D
    }

    /// The scene being edited, ready to play.
    fn runtime(&self) -> Runtime {
        let (scene, _) = Library::new(&self.dir).expand(&self.scene);
        let mut sources = script_sources(&self.dir, &scene);
        sources.extend(self.script_sources());
        let mut runtime = Runtime::new(&scene, &sources);
        runtime.space = self.is_3d();
        runtime
    }

    fn toggle_play(&mut self) {
        self.audio.stop_music();
        self.play = match self.play {
            Some(_) => None,
            None => Some(self.runtime()),
        };
        self.camera = viewport::Camera::default();
        self.tab = Tab::View;
    }

    /// Saves and writes a standalone copy of the game.
    fn export(&mut self) {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            self.save();
            if self.dirty() {
                return;
            }
            let Some(destination) = rfd::FileDialog::new().pick_folder() else {
                return;
            };
            let result = std::env::current_exe().and_then(|player| {
                crate::export::export(&self.dir, &self.project.name, &player, &destination)
            });
            match result.and_then(|folder| system::reveal(&folder)) {
                Ok(()) => self.error = None,
                Err(err) => self.error = Some(err.to_string()),
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        // Text fields keep their own shortcuts.
        let typing = ctx.egui_wants_keyboard_input();
        let pressed = |modifiers, key| ctx.input_mut(|i| i.consume_key(modifiers, key));
        if pressed(Modifiers::COMMAND, Key::S) {
            self.save();
        }
        if pressed(Modifiers::NONE, Key::F5) {
            self.toggle_play();
        }
        if self.play.is_some() {
            // The keyboard belongs to the game.
            if pressed(Modifiers::NONE, Key::Escape) {
                self.toggle_play();
            }
            return;
        }
        // The code view only reacts to save and play.
        if typing || self.code.is_some() {
            return;
        }
        // Shift variants go first: a plain shortcut also matches with Shift held.
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
            || pressed(Modifiers::COMMAND, Key::Y)
        {
            self.history.redo(&mut self.scene);
        } else if pressed(Modifiers::COMMAND, Key::Z) {
            self.history.undo(&mut self.scene);
        }
        // The system turns its copy and paste keys into these events.
        let (copy, paste) = ctx.input(|i| {
            let has = |found: fn(&egui::Event) -> bool| i.events.iter().any(found);
            (
                has(|e| matches!(e, egui::Event::Copy)),
                has(|e| matches!(e, egui::Event::Paste(_))),
            )
        });
        if copy {
            self.copy_selected(ctx);
        }
        if paste {
            self.paste();
        }
        if pressed(Modifiers::COMMAND, Key::D) {
            self.duplicate_selected();
        }
        if pressed(Modifiers::NONE, Key::Delete) || pressed(Modifiers::NONE, Key::Backspace) {
            self.delete_selected();
        }
        if pressed(Modifiers::NONE, Key::Escape) {
            self.selected = None;
        }
        // Arrows nudge the selection; with Shift they move ten times as far.
        for (key, x, y) in [
            (Key::ArrowLeft, -1.0, 0.0),
            (Key::ArrowRight, 1.0, 0.0),
            (Key::ArrowUp, 0.0, -1.0),
            (Key::ArrowDown, 0.0, 1.0),
        ] {
            if pressed(Modifiers::SHIFT, key) {
                self.nudge(x * 10.0, y * 10.0);
            } else if pressed(Modifiers::NONE, key) {
                self.nudge(x, y);
            }
        }
        if pressed(Modifiers::NONE, Key::F) {
            self.focus_selected();
        }
    }

    fn nudge(&mut self, x: f32, y: f32) {
        let space = self.is_3d();
        if let Some(node) = self.selected.and_then(|id| self.scene.get_mut(id)) {
            node.x += x;
            // In 3D the arrows move over the floor.
            if space {
                node.z -= y;
            } else {
                node.y += y;
            }
        }
    }

    fn focus_selected(&mut self) {
        if let Some(id) = self.selected {
            let world = self.scene.world(id);
            self.camera.look_at(world.x, world.y);
            self.orbit.target = self.scene.world3(id).0;
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, text: &Text) -> Outcome {
        let mut outcome = Outcome::Stay;
        ui.horizontal_wrapped(|ui| {
            if ui.button(format!("< {}", text.projects)).clicked() {
                if self.dirty() {
                    self.confirm_close = true;
                } else {
                    outcome = Outcome::Close;
                }
            }
            ui.label(theme::title(&self.project.name, 15.0));
            if self.dirty() {
                ui.colored_label(theme::ACCENT, "*")
                    .on_hover_text(text.unsaved);
            }
            ui.separator();
            let playing = self.play.is_some();
            let label = if playing { text.stop } else { text.play };
            if ui.add(theme::primary(label)).on_hover_text("F5").clicked() {
                self.toggle_play();
            }
            if playing {
                ui.weak(text.play_help);
                if let Some(error) = self.play.as_ref().and_then(|p| p.errors.first()) {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                return;
            }
            if ui.button(text.save).clicked() {
                self.save();
            }
            let undo = egui::Button::new(text.undo);
            if ui.add_enabled(self.history.can_undo(), undo).clicked() {
                self.history.undo(&mut self.scene);
            }
            let redo = egui::Button::new(text.redo);
            if ui.add_enabled(self.history.can_redo(), redo).clicked() {
                self.history.redo(&mut self.scene);
            }
            ui.separator();
            ui.menu_button(format!("+ {}", text.add_node), |ui| {
                let flat = [
                    (Kind::Rectangle, text.kind_rectangle),
                    (Kind::Circle, text.kind_circle),
                    (Kind::Text, text.kind_text),
                    (Kind::Sprite, text.kind_sprite),
                    (Kind::Particles, text.kind_particles),
                    (Kind::Instance, text.kind_instance),
                    (Kind::Empty, text.kind_empty),
                ];
                let space = [
                    (Kind::Rectangle, text.kind_box),
                    (Kind::Circle, text.kind_sphere),
                    (Kind::Cylinder, text.kind_cylinder),
                    (Kind::Cone, text.kind_cone),
                    (Kind::Torus, text.kind_torus),
                    (Kind::Model, text.kind_model),
                    (Kind::Light, text.kind_light),
                    (Kind::Camera, text.kind_camera),
                    (Kind::Text, text.kind_text),
                    (Kind::Sprite, text.kind_sprite),
                    (Kind::Particles, text.kind_particles),
                    (Kind::Instance, text.kind_instance),
                    (Kind::Empty, text.kind_empty),
                ];
                let kinds: &[_] = if self.is_3d() { &space } else { &flat };
                for &(kind, label) in kinds {
                    if ui.button(label).clicked() {
                        self.add(kind, label);
                        ui.close();
                    }
                }
            });
            // Narrow screens keep the rarer actions in a menu.
            if ui.ctx().content_rect().width() < 760.0 {
                ui.menu_button(text.more, |ui| self.secondary_actions(ui, text));
            } else {
                self.secondary_actions(ui, text);
            }
        });
        outcome
    }

    fn secondary_actions(&mut self, ui: &mut egui::Ui, text: &Text) {
        if system::CAN_REVEAL && ui.button(text.export).clicked() {
            self.export();
        }
        ui.toggle_value(&mut self.camera.snap, text.snap);
        if ui.button(text.reset_view).clicked() {
            self.camera.reset();
            self.orbit = Default::default();
        }
        if system::CAN_REVEAL && ui.button(text.show_folder).clicked() {
            if let Err(err) = system::reveal(&self.dir) {
                self.error = Some(err.to_string());
            }
        }
    }

    fn files_panel(&mut self, ui: &mut egui::Ui, text: &Text) {
        ui.horizontal_wrapped(|ui| {
            ui.label(theme::title(text.files, 14.0));
            if ui.small_button(text.refresh).clicked() {
                self.refresh_files();
            }
            if ui.small_button(text.import_project).clicked() {
                self.import(None);
            }
        });
        egui::ScrollArea::vertical()
            .id_salt("files")
            .auto_shrink(false)
            .show(ui, |ui| {
                let mut script = None;
                for file in &self.files {
                    let label = egui::RichText::new(file).monospace();
                    let Some((folder, name)) = project::managed_file(file) else {
                        ui.label(label);
                        continue;
                    };
                    ui.menu_button(label, |ui| {
                        if folder == "scripts"
                            && script::valid_name(name)
                            && ui.button(text.open).clicked()
                        {
                            script = Some(name.to_string());
                        }
                        if ui.button(text.rename).clicked() {
                            self.scene_dialog =
                                Some(SceneDialog::RenameFile(file.clone(), name.into()));
                        }
                        if ui.button(text.delete).clicked() {
                            self.scene_dialog = Some(SceneDialog::DeleteFile(file.clone()));
                        }
                    });
                }
                if let Some(name) = script {
                    self.open_script(&name);
                }
            });
    }

    pub fn show(&mut self, root: &mut egui::Ui, text: &Text) -> Outcome {
        let ctx = root.ctx().clone();
        self.poll_import(&ctx, text);
        if !self.confirm_close {
            self.shortcuts(&ctx);
        }
        // Closing the window must not lose work silently.
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_close = true;
            self.quit_after_confirm = true;
        }

        let narrow = root.available_width() < 760.0;
        let playing = self.play.is_some();
        let palette = theme::Palette::of(root.visuals().dark_mode);
        let frame = |margin: i8| {
            egui::Frame::new()
                .fill(palette.sidebar)
                .inner_margin(margin)
        };
        let mut outcome = egui::Panel::top("toolbar")
            .frame(frame(10))
            .show(root, |ui| {
                let outcome = self.toolbar(ui, text);
                if self.project.template == Template::Game3D {
                    ui.weak(text.experimental_3d);
                }
                if let Some(error) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                if narrow && !playing {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.tab, Tab::Tree, text.scene);
                        ui.selectable_value(&mut self.tab, Tab::View, text.view);
                        ui.selectable_value(&mut self.tab, Tab::Inspector, text.inspector);
                    });
                }
                outcome
            })
            .inner;

        if playing {
            egui::CentralPanel::default().show(root, |ui| {
                motion::enter(ui, "play");
                if let Some(runtime) = &mut self.play {
                    if runtime.space {
                        view3d::play(runtime, &mut self.textures, &self.dir, ui, text);
                    } else {
                        viewport::play(runtime, &mut self.textures, &self.dir, ui, text);
                    }
                }
            });
            if let Some(runtime) = &mut self.play {
                play_sounds(runtime, &mut self.audio, &self.dir);
            }
            self.change_level();
        } else if narrow {
            egui::CentralPanel::default().show(root, |ui| match self.tab {
                Tab::Tree => tree::show(self, ui, text),
                Tab::View => central(self, ui, text),
                Tab::Inspector => inspector::show(self, ui, text),
            });
        } else {
            egui::Panel::left("tree")
                .frame(frame(10))
                .resizable(true)
                .default_size(210.0)
                .show(root, |ui| {
                    egui::Panel::bottom("files")
                        .frame(frame(0))
                        .resizable(true)
                        .default_size(180.0)
                        .show(ui, |ui| self.files_panel(ui, text));
                    tree::show(self, ui, text);
                });
            egui::Panel::right("inspector")
                .frame(frame(10))
                .resizable(true)
                .default_size(260.0)
                .min_size(240.0)
                .show(root, |ui| inspector::show(self, ui, text));
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(palette.background).inner_margin(6))
                .show(root, |ui| central(self, ui, text));
        }

        self.scene_dialog(&ctx, text);

        if self.confirm_close {
            egui::Modal::new(egui::Id::unique("confirm-close")).show(&ctx, |ui| {
                ui.label(text.discard_question);
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    let mut leave = false;
                    if ui.add(theme::primary(text.save)).clicked() {
                        self.save();
                        leave = !self.dirty();
                        self.confirm_close = false;
                    }
                    if ui.button(text.discard).clicked() {
                        self.saved = self.scene.clone();
                        self.code = None;
                        leave = true;
                        self.confirm_close = false;
                    }
                    if ui.button(text.cancel).clicked() {
                        self.confirm_close = false;
                        self.quit_after_confirm = false;
                    }
                    if leave {
                        if self.quit_after_confirm {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        } else {
                            outcome = Outcome::Close;
                        }
                    }
                });
            });
        }

        if !ctx.input(|i| i.pointer.any_down()) {
            self.history.record(&self.scene);
        }
        outcome
    }
}
