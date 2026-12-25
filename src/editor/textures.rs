//! Loads the images in a project's `assets/` folder, once each.

use std::{collections::HashMap, io::Cursor, path::Path};

use eframe::egui;

const FILE_LIMIT: u64 = 16 * 1024 * 1024;
const SIDE_LIMIT: u32 = 4096;

/// An asset name is a plain image file name.
pub(super) fn valid_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg"].iter().any(|e| lower.ends_with(e))
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':'])
}

fn load(ctx: &egui::Context, path: &Path, name: &str) -> Result<egui::TextureHandle, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > FILE_LIMIT {
        return Err("file too large".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    // Guards against small files that decode into enormous images.
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(SIDE_LIMIT);
    limits.max_image_height = Some(SIDE_LIMIT);
    reader.limits(limits);
    let image = reader.decode().map_err(|e| e.to_string())?.into_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &image);
    // Nearest filtering keeps pixel art sharp.
    Ok(ctx.load_texture(name, pixels, egui::TextureOptions::NEAREST))
}

#[derive(Default)]
pub(super) struct Textures {
    loaded: HashMap<String, Option<egui::TextureHandle>>,
}

impl Textures {
    /// `None` if the image is missing or cannot be read.
    pub fn get(
        &mut self,
        ctx: &egui::Context,
        dir: &Path,
        name: &str,
    ) -> Option<egui::TextureHandle> {
        if !valid_name(name) {
            return None;
        }
        self.loaded
            .entry(name.to_string())
            .or_insert_with(|| load(ctx, &dir.join("assets").join(name), name).ok())
            .clone()
    }

    /// Forget everything, so changed files are read again.
    pub fn clear(&mut self) {
        self.loaded.clear();
    }
}
