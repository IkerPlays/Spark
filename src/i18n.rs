//! UI strings. A missing translation is a compile error.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    En,
    Es,
    Fr,
    It,
    De,
}

impl Lang {
    /// Every language with the name its speakers use.
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::En, "English"),
        (Self::Es, "Español"),
        (Self::Fr, "Français"),
        (Self::It, "Italiano"),
        (Self::De, "Deutsch"),
    ];

    /// Picks a language for a locale such as `fr-CA`, English if unsupported.
    pub fn from_locale(locale: &str) -> Self {
        let locale = locale.to_ascii_lowercase();
        match locale.split(['-', '_', '.']).next() {
            Some("es") => Self::Es,
            Some("fr") => Self::Fr,
            Some("it") => Self::It,
            Some("de") => Self::De,
            _ => Self::En,
        }
    }

    pub fn system() -> Self {
        sys_locale::get_locale().map_or(Self::En, |l| Self::from_locale(&l))
    }

    pub fn text(self) -> &'static Text {
        match self {
            Self::En => &EN,
            Self::Es => &ES,
            Self::Fr => &FR,
            Self::It => &IT,
            Self::De => &DE,
        }
    }
}

macro_rules! texts {
    ($($key:ident: $en:literal, $es:literal, $fr:literal, $it:literal, $de:literal;)*) => {
        pub struct Text { $(pub $key: &'static str,)* }
        static EN: Text = Text { $($key: $en,)* };
        static ES: Text = Text { $($key: $es,)* };
        static FR: Text = Text { $($key: $fr,)* };
        static IT: Text = Text { $($key: $it,)* };
        static DE: Text = Text { $($key: $de,)* };
    };
}

texts! {
    projects: "Projects", "Proyectos", "Projets", "Progetti", "Projekte";
    settings: "Settings", "Ajustes", "Paramètres", "Impostazioni", "Einstellungen";
    new_project: "New project", "Nuevo proyecto", "Nouveau projet", "Nuovo progetto", "Neues Projekt";
    import_project: "Import", "Importar", "Importer", "Importa", "Importieren";
    project_name: "Project name", "Nombre del proyecto", "Nom du projet", "Nome del progetto", "Projektname";
    location: "Location", "Ubicación", "Emplacement", "Percorso", "Speicherort";
    browse: "Browse…", "Examinar…", "Parcourir…", "Sfoglia…", "Durchsuchen…";
    template: "Template", "Plantilla", "Modèle", "Modello", "Vorlage";
    template_empty: "Empty", "Vacío", "Vide", "Vuoto", "Leer";
    template_2d: "2D game", "Juego 2D", "Jeu 2D", "Gioco 2D", "2D-Spiel";
    template_3d: "3D game", "Juego 3D", "Jeu 3D", "Gioco 3D", "3D-Spiel";
    create: "Create", "Crear", "Créer", "Crea", "Erstellen";
    cancel: "Cancel", "Cancelar", "Annuler", "Annulla", "Abbrechen";
    open: "Open", "Abrir", "Ouvrir", "Apri", "Öffnen";
    remove: "Remove from list", "Quitar de la lista", "Retirer de la liste", "Rimuovi dall'elenco", "Aus Liste entfernen";
    no_projects: "No projects yet. Create your first one!", "Aún no hay proyectos. ¡Crea el primero!", "Aucun projet. Créez le premier !", "Ancora nessun progetto. Crea il primo!", "Noch keine Projekte. Erstelle dein erstes!";
    missing: "Project not found", "Proyecto no encontrado", "Projet introuvable", "Progetto non trovato", "Projekt nicht gefunden";
    err_name: "Invalid project name.", "Nombre de proyecto no válido.", "Nom de projet non valide.", "Nome del progetto non valido.", "Ungültiger Projektname.";
    err_not_empty: "That folder already exists and is not empty.", "Esa carpeta ya existe y no está vacía.", "Ce dossier existe déjà et n'est pas vide.", "La cartella esiste già e non è vuota.", "Der Ordner existiert bereits und ist nicht leer.";
    err_not_project: "That folder has no project.spark file.", "Esa carpeta no tiene un archivo project.spark.", "Ce dossier n'a pas de fichier project.spark.", "La cartella non contiene un file project.spark.", "Der Ordner enthält keine project.spark-Datei.";
    err_io: "File error", "Error de archivo", "Erreur de fichier", "Errore di file", "Dateifehler";
    language: "Language", "Idioma", "Langue", "Lingua", "Sprache";
    theme: "Theme", "Tema", "Thème", "Tema", "Design";
    theme_dark: "Dark", "Oscuro", "Sombre", "Scuro", "Dunkel";
    theme_light: "Light", "Claro", "Clair", "Chiaro", "Hell";
    ui_scale: "Interface scale", "Escala de la interfaz", "Échelle de l'interface", "Scala dell'interfaccia", "Oberflächenskalierung";
    projects_dir: "Projects folder", "Carpeta de proyectos", "Dossier des projets", "Cartella dei progetti", "Projektordner";
    updates: "Updates", "Actualizaciones", "Mises à jour", "Aggiornamenti", "Updates";
    check_on_start: "Check for updates on startup", "Buscar actualizaciones al iniciar", "Rechercher des mises à jour au démarrage", "Controlla aggiornamenti all'avvio", "Beim Start nach Updates suchen";
    devbuilds: "Include devbuilds", "Incluir devbuilds", "Inclure les devbuilds", "Includi le devbuild", "Devbuilds einbeziehen";
    check_now: "Check now", "Buscar ahora", "Vérifier", "Controlla ora", "Jetzt suchen";
    checking: "Checking…", "Buscando…", "Recherche…", "Controllo…", "Suche läuft…";
    up_to_date: "Spark is up to date.", "Spark está actualizado.", "Spark est à jour.", "Spark è aggiornato.", "Spark ist aktuell.";
    available: "New version available:", "Nueva versión disponible:", "Nouvelle version disponible :", "Nuova versione disponibile:", "Neue Version verfügbar:";
    install: "Update", "Actualizar", "Mettre à jour", "Aggiorna", "Aktualisieren";
    download: "Download", "Descargar", "Télécharger", "Scarica", "Herunterladen";
    installing: "Downloading and installing…", "Descargando e instalando…", "Téléchargement et installation…", "Download e installazione…", "Wird geladen und installiert…";
    restart_needed: "Update installed.", "Actualización instalada.", "Mise à jour installée.", "Aggiornamento installato.", "Update installiert.";
    restart: "Restart Spark", "Reiniciar Spark", "Redémarrer Spark", "Riavvia Spark", "Spark neu starten";
    update_failed: "Update failed:", "Falló la actualización:", "Échec de la mise à jour :", "Aggiornamento non riuscito:", "Update fehlgeschlagen:";
    version: "Version", "Versión", "Version", "Versione", "Version";
    search: "Search projects", "Buscar proyectos", "Rechercher des projets", "Cerca progetti", "Projekte suchen";
    sort_recent: "Recent", "Recientes", "Récents", "Recenti", "Zuletzt";
    sort_name: "Name", "Nombre", "Nom", "Nome", "Name";
    no_match: "No project matches the search.", "Ningún proyecto coincide con la búsqueda.", "Aucun projet ne correspond.", "Nessun progetto corrisponde.", "Kein Projekt passt zur Suche.";
    show_folder: "Show folder", "Ver carpeta", "Voir le dossier", "Mostra cartella", "Ordner anzeigen";
    about: "About", "Acerca de", "À propos", "Informazioni", "Über";
    about_text: "Free and open source game engine.", "Motor de juegos libre y open source.", "Moteur de jeu libre et open source.", "Motore di gioco libero e open source.", "Freie Open-Source-Spiel-Engine.";
    source_code: "Source code", "Código fuente", "Code source", "Codice sorgente", "Quellcode";
    report_bug: "Report a bug", "Reportar un error", "Signaler un bug", "Segnala un bug", "Fehler melden";
    release_notes: "Release notes", "Notas de la versión", "Notes de version", "Note di rilascio", "Versionshinweise";
    shortcuts: "Ctrl+N: new project · Esc: cancel", "Ctrl+N: nuevo proyecto · Esc: cancelar", "Ctrl+N : nouveau projet · Échap : annuler", "Ctrl+N: nuovo progetto · Esc: annulla", "Strg+N: neues Projekt · Esc: abbrechen";
    save: "Save", "Guardar", "Enregistrer", "Salva", "Speichern";
    unsaved: "Unsaved changes", "Cambios sin guardar", "Modifications non enregistrées", "Modifiche non salvate", "Ungespeicherte Änderungen";
    undo: "Undo", "Deshacer", "Annuler", "Annulla", "Rückgängig";
    redo: "Redo", "Rehacer", "Rétablir", "Ripeti", "Wiederholen";
    add_node: "Add", "Añadir", "Ajouter", "Aggiungi", "Hinzufügen";
    kind_rectangle: "Rectangle", "Rectángulo", "Rectangle", "Rettangolo", "Rechteck";
    kind_circle: "Circle", "Círculo", "Cercle", "Cerchio", "Kreis";
    kind_text: "Text", "Texto", "Texte", "Testo", "Text";
    kind_empty: "Group", "Grupo", "Groupe", "Gruppo", "Gruppe";
    reset_view: "Reset view", "Restablecer vista", "Recentrer la vue", "Reimposta vista", "Ansicht zurücksetzen";
    files: "Files", "Archivos", "Fichiers", "File", "Dateien";
    refresh: "Refresh", "Actualizar lista", "Actualiser", "Aggiorna elenco", "Neu laden";
    scene: "Scene", "Escena", "Scène", "Scena", "Szene";
    view: "View", "Vista", "Vue", "Vista", "Ansicht";
    inspector: "Inspector", "Inspector", "Inspecteur", "Ispettore", "Inspektor";
    empty_scene: "Empty scene. Use Add.", "Escena vacía. Usa Añadir.", "Scène vide. Utilisez Ajouter.", "Scena vuota. Usa Aggiungi.", "Leere Szene. Nutze Hinzufügen.";
    duplicate: "Duplicate", "Duplicar", "Dupliquer", "Duplica", "Duplizieren";
    delete: "Delete", "Eliminar", "Supprimer", "Elimina", "Löschen";
    focus: "Focus", "Enfocar", "Cadrer", "Inquadra", "Fokussieren";
    nothing_selected: "Select a node.", "Selecciona un nodo.", "Sélectionnez un nœud.", "Seleziona un nodo.", "Wähle einen Knoten.";
    name: "Name", "Nombre", "Nom", "Nome", "Name";
    parent: "Parent", "Padre", "Parent", "Genitore", "Elternknoten";
    none: "None", "Ninguno", "Aucun", "Nessuno", "Keiner";
    visible: "Visible", "Visible", "Visible", "Visibile", "Sichtbar";
    rotation: "Rotation", "Rotación", "Rotation", "Rotazione", "Drehung";
    scale: "Scale", "Escala", "Échelle", "Scala", "Skalierung";
    size: "Size", "Tamaño", "Taille", "Dimensione", "Größe";
    width: "Width", "Ancho", "Largeur", "Larghezza", "Breite";
    height: "Height", "Alto", "Hauteur", "Altezza", "Höhe";
    color: "Color", "Color", "Couleur", "Colore", "Farbe";
    discard_question: "There are unsaved changes.", "Hay cambios sin guardar.", "Des modifications ne sont pas enregistrées.", "Ci sono modifiche non salvate.", "Es gibt ungespeicherte Änderungen.";
    discard: "Discard", "Descartar", "Abandonner", "Scarta", "Verwerfen";
    play: "Play", "Jugar", "Jouer", "Gioca", "Spielen";
    stop: "Stop", "Parar", "Arrêter", "Ferma", "Stopp";
    play_help: "Arrows or WASD to move, Space to jump, Esc to stop", "Flechas o WASD para moverte, Espacio para saltar, Esc para parar", "Flèches ou WASD pour bouger, Espace pour sauter, Échap pour arrêter", "Frecce o WASD per muoverti, Spazio per saltare, Esc per fermare", "Pfeile oder WASD bewegen, Leertaste springt, Esc stoppt";
    jump: "Jump", "Saltar", "Sauter", "Salta", "Springen";
    physics: "Physics", "Físicas", "Physique", "Fisica", "Physik";
    body_static: "Solid", "Sólido", "Solide", "Solido", "Fest";
    body_dynamic: "Falls", "Cae", "Tombe", "Cade", "Fällt";
    body_player: "Player", "Jugador", "Joueur", "Giocatore", "Spieler";
    script: "Script", "Script", "Script", "Script", "Skript";
    new_script: "New script", "Nuevo script", "Nouveau script", "Nuovo script", "Neues Skript";
    kind_box: "Box", "Caja", "Boîte", "Scatola", "Quader";
    kind_sphere: "Sphere", "Esfera", "Sphère", "Sfera", "Kugel";
    kind_cylinder: "Cylinder", "Cilindro", "Cylindre", "Cilindro", "Zylinder";
    kind_cone: "Cone", "Cono", "Cône", "Cono", "Kegel";
    kind_torus: "Ring", "Aro", "Anneau", "Anello", "Ring";
    kind_light: "Light", "Luz", "Lumière", "Luce", "Licht";
    kind_camera: "Camera", "Cámara", "Caméra", "Telecamera", "Kamera";
    material: "Material", "Material", "Matériau", "Materiale", "Material";
    metallic: "Metallic", "Metálico", "Métallique", "Metallico", "Metallisch";
    roughness: "Roughness", "Rugosidad", "Rugosité", "Ruvidità", "Rauheit";
    emission: "Glow", "Brillo propio", "Émission", "Emissione", "Leuchten";
    energy: "Energy", "Intensidad", "Intensité", "Intensità", "Stärke";
    range: "Range", "Alcance", "Portée", "Portata", "Reichweite";
    field_of_view: "Field of view", "Campo de visión", "Champ de vision", "Campo visivo", "Sichtfeld";
    look_down: "Look down", "Mirar abajo", "Vers le bas", "In basso", "Neigung";
    world: "World", "Mundo", "Monde", "Mondo", "Welt";
    sun: "Sun", "Sol", "Soleil", "Sole", "Sonne";
    sun_angle: "Sun angle", "Ángulo del sol", "Angle du soleil", "Angolo del sole", "Sonnenwinkel";
    sun_height: "Sun height", "Altura del sol", "Hauteur du soleil", "Altezza del sole", "Sonnenhöhe";
    ambient: "Ambient light", "Luz ambiente", "Lumière ambiante", "Luce ambientale", "Umgebungslicht";
    sky: "Sky", "Cielo", "Ciel", "Cielo", "Himmel";
    horizon: "Horizon", "Horizonte", "Horizon", "Orizzonte", "Horizont";
    ground_color: "Ground", "Suelo", "Sol", "Terreno", "Boden";
    fog: "Fog", "Niebla", "Brouillard", "Nebbia", "Nebel";
    reset: "Reset", "Restablecer", "Réinitialiser", "Ripristina", "Zurücksetzen";
    kind_model: "Model", "Modelo", "Modèle", "Modello", "Modell";
    broken_model: "This model could not be read.", "No se ha podido leer este modelo.", "Impossible de lire ce modèle.", "Impossibile leggere questo modello.", "Dieses Modell konnte nicht gelesen werden.";
    body_rigid: "Rigid (bounces)", "Rígido (rebota)", "Rigide (rebondit)", "Rigido (rimbalza)", "Starr (springt)";
    body_area: "Area (detects)", "Zona (detecta)", "Zone (détecte)", "Area (rileva)", "Bereich (erkennt)";
    bounce: "Bounce", "Rebote", "Rebond", "Rimbalzo", "Sprungkraft";
    kind_particles: "Particles", "Partículas", "Particules", "Particelle", "Partikel";
    kind_instance: "Scene instance", "Escena dentro", "Scène incluse", "Scena inclusa", "Unterszene";
    amount: "Amount", "Cantidad", "Quantité", "Quantità", "Anzahl";
    lifetime: "Lifetime", "Duración", "Durée de vie", "Durata", "Lebensdauer";
    speed: "Speed", "Velocidad", "Vitesse", "Velocità", "Tempo";
    spread: "Spread", "Dispersión", "Dispersion", "Dispersione", "Streuung";
    gravity: "Gravity", "Gravedad", "Gravité", "Gravità", "Schwerkraft";
    animation: "Animation", "Animación", "Animation", "Animazione", "Animation";
    add_key: "Add key", "Añadir fotograma", "Ajouter une clé", "Aggiungi chiave", "Schlüssel setzen";
    repeat: "Repeat", "Repetir", "Répéter", "Ripeti", "Wiederholen";
    preview: "Preview", "Vista previa", "Aperçu", "Anteprima", "Vorschau";
    on_screen: "Fixed on screen", "Fijo en pantalla", "Fixe à l'écran", "Fisso sullo schermo", "Fest am Bildschirm";
    glow: "Glow", "Resplandor", "Halo", "Bagliore", "Glühen";
    kind_sprite: "Sprite", "Sprite", "Sprite", "Sprite", "Sprite";
    image: "Image", "Imagen", "Image", "Immagine", "Bild";
    camera_follows: "Camera follows", "Cámara sigue", "Caméra suit", "La camera segue", "Kamera folgt";
    export: "Export game", "Exportar juego", "Exporter le jeu", "Esporta gioco", "Spiel exportieren";
    snap: "Snap", "Imán", "Aimant", "Calamita", "Einrasten";
    experimental_3d: "Drag to turn the view, right button to slide it. The arrows, ring and square move, turn and scale.", "Arrastra para girar la vista, con el botón derecho para desplazarla. Flechas, aro y cuadrado mueven, giran y escalan.", "Glissez pour tourner la vue, avec le bouton droit pour la déplacer. Flèches, anneau et carré déplacent, tournent et redimensionnent.", "Trascina per ruotare la vista, col tasto destro per spostarla. Frecce, anello e quadrato spostano, ruotano e ridimensionano.", "Ziehen dreht die Ansicht, mit rechter Taste verschieben. Pfeile, Ring und Quadrat bewegen, drehen und skalieren.";
    delete_file_question: "Delete this file for good?", "¿Eliminar este archivo para siempre?", "Supprimer définitivement ce fichier ?", "Eliminare definitivamente questo file?", "Diese Datei endgültig löschen?";
    unsupported_file: "Choose a PNG or JPG image, a WAV, OGG or MP3 sound, or a GLB, glTF or OBJ model.", "Elige una imagen PNG o JPG, un sonido WAV, OGG o MP3, o un modelo GLB, glTF u OBJ.", "Choisissez une image PNG ou JPG, un son WAV, OGG ou MP3, ou un modèle GLB, glTF ou OBJ.", "Scegli un'immagine PNG o JPG, un suono WAV, OGG o MP3, o un modello GLB, glTF o OBJ.", "Wähle ein PNG- oder JPG-Bild, einen WAV-, OGG- oder MP3-Ton oder ein GLB-, glTF- oder OBJ-Modell.";
    frames: "Frames", "Fotogramas", "Images", "Fotogrammi", "Einzelbilder";
    depth: "Depth", "Fondo", "Profondeur", "Profondità", "Tiefe";
    installer_opened: "Follow the installer to finish.", "Sigue el instalador para terminar.", "Suivez l'installateur pour terminer.", "Segui l'installazione per terminare.", "Folge dem Installationsprogramm.";
    open_installer: "Open installer again", "Abrir el instalador otra vez", "Rouvrir l'installateur", "Riapri l'installazione", "Installer erneut öffnen";
    quit: "Close Spark", "Cerrar Spark", "Fermer Spark", "Chiudi Spark", "Spark schließen";
    install_altstore: "Install with AltStore", "Instalar con AltStore", "Installer avec AltStore", "Installa con AltStore", "Mit AltStore installieren";
    tagline: "Make your next game.", "Crea tu próximo juego.", "Créez votre prochain jeu.", "Crea il tuo prossimo gioco.", "Erstelle dein nächstes Spiel.";
    appearance: "Appearance", "Apariencia", "Apparence", "Aspetto", "Darstellung";
    general: "General", "General", "Général", "Generale", "Allgemein";
    node_section: "Node", "Nodo", "Nœud", "Nodo", "Knoten";
    transform: "Transform", "Transformación", "Transformation", "Trasformazione", "Transformation";
    look: "Look", "Aspecto", "Apparence", "Aspetto", "Aussehen";
    choose_project_file: "Choose project.spark…", "Elegir project.spark…", "Choisir project.spark…", "Scegli project.spark…", "project.spark wählen…";
    copy_project_folder: "Copy a project folder into Spark…", "Copiar una carpeta de proyecto a Spark…", "Copier un dossier de projet dans Spark…", "Copia una cartella di progetto in Spark…", "Projektordner nach Spark kopieren…";
    storage_permission: "Allow access to all files, then try again.", "Permite el acceso a todos los archivos y vuelve a probar.", "Autorisez l'accès à tous les fichiers, puis réessayez.", "Consenti l'accesso a tutti i file e riprova.", "Erlaube den Zugriff auf alle Dateien und versuche es erneut.";
    unsupported_location: "Choose a place in the device's storage.", "Elige un sitio en el almacenamiento del dispositivo.", "Choisissez un emplacement dans le stockage de l'appareil.", "Scegli una posizione nella memoria del dispositivo.", "Wähle einen Ort im Gerätespeicher.";
    rename: "Rename", "Renombrar", "Renommer", "Rinomina", "Umbenennen";
    delete_project_question: "Delete this project? Its scenes, scripts and assets are removed for good.", "¿Eliminar este proyecto? Sus escenas, scripts y recursos se borran para siempre.", "Supprimer ce projet ? Ses scènes, scripts et ressources sont effacés définitivement.", "Eliminare questo progetto? Scene, script e risorse vengono cancellati per sempre.", "Dieses Projekt löschen? Szenen, Skripte und Dateien werden endgültig entfernt.";
    delete_scene_question: "Delete this scene for good?", "¿Eliminar esta escena para siempre?", "Supprimer définitivement cette scène ?", "Eliminare definitivamente questa scena?", "Diese Szene endgültig löschen?";
    template_top_down: "Top-down game", "Juego visto desde arriba", "Jeu vu de dessus", "Gioco visto dall'alto", "Spiel von oben";
    body_top_down: "Player (top-down)", "Jugador (desde arriba)", "Joueur (vu de dessus)", "Giocatore (dall'alto)", "Spieler (von oben)";
    copy: "Copy", "Copiar", "Copier", "Copia", "Kopieren";
    paste: "Paste", "Pegar", "Coller", "Incolla", "Einfügen";
    new_scene: "New scene", "Nueva escena", "Nouvelle scène", "Nuova scena", "Neue Szene";
    more: "More", "Más", "Plus", "Altro", "Mehr";
    behavior: "Behavior", "Comportamiento", "Comportement", "Comportamento", "Verhalten";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_language_from_the_locale() {
        assert_eq!(Lang::from_locale("fr-CA"), Lang::Fr);
        assert_eq!(Lang::from_locale("de_AT.UTF-8"), Lang::De);
        assert_eq!(Lang::from_locale("it"), Lang::It);
        assert_eq!(Lang::from_locale("es-419"), Lang::Es);
        assert_eq!(Lang::from_locale("pt-BR"), Lang::En);
    }
}
