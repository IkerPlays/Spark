//! Node scripts written in Rhai. The script body runs on every physics step.
//!
//! Scripts come from projects that may have been downloaded, so they get no
//! access to files or the system and have tight limits.

use rhai::{Array, Dynamic, Engine, Map, Scope, AST};

use crate::scene::Node;

pub const EXTENSION: &str = ".rhai";

/// Text a new script starts with.
pub const TEMPLATE: &str = "// Runs 120 times per second while playing.
// x, y, z, rotation, scale, vx, vy, vz, visible, text, destroy, go_to, sound, music, emit, animation
// dt, time, grounded, left, right, up, down, jump, touching, signals, state

rotation += 90.0 * dt;
";

/// A script name is a plain file name inside `scripts/`.
pub fn valid_name(name: &str) -> bool {
    name.len() > EXTENSION.len()
        && name.len() <= 64
        && name.ends_with(EXTENSION)
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':'])
}

/// What a script can read besides its own node.
pub struct Context {
    pub dt: f32,
    pub time: f32,
    pub grounded: bool,
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
    pub jump: bool,
    /// Names of the nodes overlapping this one.
    pub touching: Vec<String>,
    /// What other scripts emitted in the step before.
    pub signals: Vec<String>,
}

fn engine() -> Engine {
    let mut engine = Engine::new();
    engine.set_max_operations(20_000);
    engine.set_max_call_levels(16);
    engine.set_max_expr_depths(64, 32);
    engine.set_max_string_size(4096);
    engine.set_max_array_size(1024);
    engine.set_max_map_size(256);
    // Projects cannot load other files or print to the console.
    engine.set_max_modules(0);
    engine.on_print(|_| {});
    engine.on_debug(|_, _, _| {});
    engine
}

/// Returns the error message of a script that does not compile.
pub fn syntax_error(source: &str) -> Option<String> {
    engine().compile(source).err().map(|e| e.to_string())
}

/// What a script asked for, besides changing its node.
#[derive(Debug, Default)]
pub struct Request {
    pub destroy: bool,
    /// Name of the scene to change to.
    pub go_to: Option<String>,
    /// Sound file to play.
    pub sound: Option<String>,
    /// Track to loop, or `"stop"`.
    pub music: Option<String>,
    /// Signal for every script to see in the next step.
    pub emit: Option<String>,
}

/// A compiled script and the variables it keeps between steps.
pub struct Script {
    engine: Engine,
    ast: AST,
    state: Map,
}

fn number(scope: &Scope, name: &str, fallback: f32) -> f32 {
    let value = scope.get_value::<Dynamic>(name);
    let number = value.and_then(|v| {
        v.as_float()
            .map(|f| f as f32)
            .or_else(|_| v.as_int().map(|i| i as f32))
            .ok()
    });
    number.filter(|n| n.is_finite()).unwrap_or(fallback)
}

impl Script {
    pub fn compile(source: &str) -> Result<Self, String> {
        let engine = engine();
        let ast = engine.compile(source).map_err(|e| e.to_string())?;
        Ok(Self {
            engine,
            ast,
            state: Map::new(),
        })
    }

    /// Runs one step.
    pub fn run(
        &mut self,
        node: &mut Node,
        velocity: &mut [f32; 3],
        context: Context,
    ) -> Result<Request, String> {
        let mut scope = Scope::new();
        for (name, value) in [
            ("x", node.x),
            ("y", node.y),
            ("z", node.z),
            ("rotation", node.rotation),
            ("scale", node.scale),
            ("vx", velocity[0]),
            ("vy", velocity[1]),
            ("vz", velocity[2]),
        ] {
            scope.push(name, f64::from(value));
        }
        scope.push("visible", node.visible);
        scope.push("text", node.text.clone());
        scope.push("animation", node.clip.clone());
        scope.push("destroy", false);
        scope.push("go_to", String::new());
        scope.push("sound", String::new());
        scope.push("music", String::new());
        scope.push("emit", String::new());
        scope.push_constant("dt", f64::from(context.dt));
        scope.push_constant("time", f64::from(context.time));
        scope.push_constant("grounded", context.grounded);
        scope.push_constant("left", context.left);
        scope.push_constant("right", context.right);
        scope.push_constant("up", context.up);
        scope.push_constant("down", context.down);
        scope.push_constant("jump", context.jump);
        let touching: Array = context.touching.into_iter().map(Into::into).collect();
        scope.push_constant("touching", touching);
        let signals: Array = context.signals.into_iter().map(Into::into).collect();
        scope.push_constant("signals", signals);
        scope.push("state", std::mem::take(&mut self.state));

        let result = self.engine.run_ast_with_scope(&mut scope, &self.ast);
        self.state = scope.get_value("state").unwrap_or_default();
        result.map_err(|e| e.to_string())?;

        node.x = number(&scope, "x", node.x);
        node.y = number(&scope, "y", node.y);
        node.z = number(&scope, "z", node.z);
        node.rotation = number(&scope, "rotation", node.rotation);
        node.scale = number(&scope, "scale", node.scale).max(0.0);
        for (axis, name) in ["vx", "vy", "vz"].into_iter().enumerate() {
            velocity[axis] = number(&scope, name, velocity[axis]);
        }
        node.visible = scope.get_value("visible").unwrap_or(node.visible);
        if let Some(text) = scope.get_value::<Dynamic>("text") {
            node.text = text.to_string();
        }
        if let Some(animation) = scope.get_value::<String>("animation") {
            node.clip = animation;
        }
        Ok(Request {
            destroy: scope.get_value("destroy").unwrap_or(false),
            go_to: scope
                .get_value::<String>("go_to")
                .filter(|name| !name.is_empty()),
            sound: scope
                .get_value::<String>("sound")
                .filter(|name| !name.is_empty()),
            music: scope
                .get_value::<String>("music")
                .filter(|name| !name.is_empty()),
            emit: scope
                .get_value::<String>("emit")
                .filter(|name| !name.is_empty()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> Context {
        Context {
            dt: 0.5,
            time: 0.0,
            grounded: false,
            left: false,
            right: false,
            up: false,
            down: false,
            jump: false,
            touching: vec!["Player".into()],
            signals: Vec::new(),
        }
    }

    #[test]
    fn reads_and_writes_the_node() {
        let source = "state.n = if \"n\" in state { state.n + 1 } else { 1 };
            x += 10 * dt; y = 7; text = state.n; destroy = touching.contains(\"Player\");";
        let mut script = Script::compile(source).unwrap();
        let mut node = Node::default();
        let mut velocity = [0.0; 3];
        assert!(
            script
                .run(&mut node, &mut velocity, context())
                .unwrap()
                .destroy
        );
        script.run(&mut node, &mut velocity, context()).unwrap();
        assert_eq!((node.x, node.y, node.text.as_str()), (10.0, 7.0, "2"));
    }

    #[test]
    fn endless_loops_and_imports_fail() {
        let mut script = Script::compile("loop {}").unwrap();
        let mut node = Node::default();
        assert!(script.run(&mut node, &mut [0.0; 3], context()).is_err());
        let mut script = Script::compile("import \"other\" as o;").unwrap();
        assert!(script.run(&mut node, &mut [0.0; 3], context()).is_err());
        assert!(syntax_error("let = ;").is_some());
        assert!(valid_name("a.rhai") && !valid_name("../a.rhai") && !valid_name("a.txt"));
    }
}
