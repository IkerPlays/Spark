//! UI strings. A missing translation is a compile error.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    En,
    Es,
}

impl Lang {
    pub fn system() -> Self {
        match sys_locale::get_locale() {
            Some(locale) if locale.to_ascii_lowercase().starts_with("es") => Self::Es,
            _ => Self::En,
        }
    }

    pub fn text(self) -> &'static Text {
        match self {
            Self::En => &EN,
            Self::Es => &ES,
        }
    }
}

macro_rules! texts {
    ($($key:ident: $en:literal, $es:literal;)*) => {
        pub struct Text { $(pub $key: &'static str,)* }
        static EN: Text = Text { $($key: $en,)* };
        static ES: Text = Text { $($key: $es,)* };
    };
}

texts! {
    projects: "Projects", "Proyectos";
    settings: "Settings", "Ajustes";
    new_project: "New project", "Nuevo proyecto";
    import_project: "Import", "Importar";
    project_name: "Project name", "Nombre del proyecto";
    location: "Location", "Ubicación";
    browse: "Browse…", "Examinar…";
    template: "Template", "Plantilla";
    template_empty: "Empty", "Vacío";
    template_2d: "2D game", "Juego 2D";
    template_3d: "3D game", "Juego 3D";
    create: "Create", "Crear";
    cancel: "Cancel", "Cancelar";
    open: "Open", "Abrir";
    remove: "Remove from list", "Quitar de la lista";
    no_projects: "No projects yet. Create your first one!", "Aún no hay proyectos. ¡Crea el primero!";
    missing: "Project not found", "Proyecto no encontrado";
    err_name: "Invalid project name.", "Nombre de proyecto no válido.";
    err_not_empty: "That folder already exists and is not empty.", "Esa carpeta ya existe y no está vacía.";
    err_not_project: "That folder has no project.spark file.", "Esa carpeta no tiene un archivo project.spark.";
    err_io: "File error", "Error de archivo";
    language: "Language", "Idioma";
    theme: "Theme", "Tema";
    theme_dark: "Dark", "Oscuro";
    theme_light: "Light", "Claro";
    ui_scale: "Interface scale", "Escala de la interfaz";
    projects_dir: "Projects folder", "Carpeta de proyectos";
    updates: "Updates", "Actualizaciones";
    check_on_start: "Check for updates on startup", "Buscar actualizaciones al iniciar";
    devbuilds: "Include devbuilds", "Incluir devbuilds";
    check_now: "Check now", "Buscar ahora";
    checking: "Checking…", "Buscando…";
    up_to_date: "Spark is up to date.", "Spark está actualizado.";
    available: "New version available:", "Nueva versión disponible:";
    install: "Update", "Actualizar";
    download: "Download", "Descargar";
    installing: "Downloading and installing…", "Descargando e instalando…";
    restart_needed: "Update installed.", "Actualización instalada.";
    restart: "Restart Spark", "Reiniciar Spark";
    update_failed: "Update failed:", "Falló la actualización:";
    version: "Version", "Versión";
    search: "Search projects", "Buscar proyectos";
    sort_recent: "Recent", "Recientes";
    sort_name: "Name", "Nombre";
    no_match: "No project matches the search.", "Ningún proyecto coincide con la búsqueda.";
    show_folder: "Show folder", "Ver carpeta";
    about: "About", "Acerca de";
    about_text: "Free and open source game engine.", "Motor de juegos libre y open source.";
    source_code: "Source code", "Código fuente";
    report_bug: "Report a bug", "Reportar un error";
    release_notes: "Release notes", "Notas de la versión";
    shortcuts: "Ctrl+N: new project · Esc: cancel", "Ctrl+N: nuevo proyecto · Esc: cancelar";
    save: "Save", "Guardar";
    unsaved: "Unsaved changes", "Cambios sin guardar";
    undo: "Undo", "Deshacer";
    redo: "Redo", "Rehacer";
    add_node: "Add", "Añadir";
    kind_rectangle: "Rectangle", "Rectángulo";
    kind_circle: "Circle", "Círculo";
    kind_text: "Text", "Texto";
    kind_empty: "Group", "Grupo";
    reset_view: "Reset view", "Restablecer vista";
    files: "Files", "Archivos";
    refresh: "Refresh", "Actualizar lista";
    scene: "Scene", "Escena";
    view: "View", "Vista";
    inspector: "Inspector", "Inspector";
    empty_scene: "Empty scene. Use Add.", "Escena vacía. Usa Añadir.";
    duplicate: "Duplicate", "Duplicar";
    delete: "Delete", "Eliminar";
    focus: "Focus", "Enfocar";
    nothing_selected: "Select a node.", "Selecciona un nodo.";
    name: "Name", "Nombre";
    parent: "Parent", "Padre";
    none: "None", "Ninguno";
    visible: "Visible", "Visible";
    rotation: "Rotation", "Rotación";
    scale: "Scale", "Escala";
    size: "Size", "Tamaño";
    width: "Width", "Ancho";
    height: "Height", "Alto";
    color: "Color", "Color";
    discard_question: "There are unsaved changes.", "Hay cambios sin guardar.";
    discard: "Discard", "Descartar";
    play: "Play", "Jugar";
    stop: "Stop", "Parar";
    play_help: "Arrows or WASD to move, Space to jump, Esc to stop", "Flechas o WASD para moverte, Espacio para saltar, Esc para parar";
    jump: "Jump", "Saltar";
    physics: "Physics", "Físicas";
    body_static: "Solid", "Sólido";
    body_dynamic: "Falls", "Cae";
    body_player: "Player", "Jugador";
    script: "Script", "Script";
    new_script: "New script", "Nuevo script";
    kind_sprite: "Sprite", "Sprite";
    image: "Image", "Imagen";
    camera_follows: "Camera follows", "Cámara sigue";
    export: "Export game", "Exportar juego";
    snap: "Snap", "Imán";
    no_3d_yet: "3D is not supported yet: this project opens a 2D scene.", "Todavía no hay 3D: este proyecto abre una escena 2D.";
    installer_opened: "Follow the installer to finish.", "Sigue el instalador para terminar.";
    open_installer: "Open installer again", "Abrir el instalador otra vez";
    quit: "Close Spark", "Cerrar Spark";
    install_altstore: "Install with AltStore", "Instalar con AltStore";
}
