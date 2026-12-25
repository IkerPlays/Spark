//! Plays the sound effects scripts ask for, from the project's `assets/`.

use std::{
    collections::BTreeMap,
    io::Cursor,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink};

/// Larger files are not effects, and would be decoded on the game thread.
const MAX_BYTES: u64 = 5 * 1024 * 1024;
/// The same sound does not start again sooner than this, so a script that asks
/// on every step does not pile up hundreds of copies.
const REPEAT: Duration = Duration::from_millis(80);

/// A sound name is a plain file name inside `assets/`.
pub fn valid_name(name: &str) -> bool {
    let extension = name
        .rsplit_once('.')
        .map(|(stem, ext)| (stem, ext.to_ascii_lowercase()));
    name.len() <= 100
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':'])
        && matches!(extension, Some((stem, ext)) if !stem.is_empty()
            && matches!(ext.as_str(), "wav" | "ogg" | "mp3"))
}

#[derive(Default)]
pub struct Audio {
    /// `None` until the first sound; `Some(None)` if there is no audio device.
    device: Option<Option<MixerDeviceSink>>,
    files: BTreeMap<String, Arc<[u8]>>,
    started: BTreeMap<String, Instant>,
}

impl Audio {
    fn file(&mut self, dir: &Path, name: &str) -> Result<Arc<[u8]>, String> {
        if let Some(bytes) = self.files.get(name) {
            return Ok(bytes.clone());
        }
        if !valid_name(name) {
            return Err(format!("{name}: not a .wav, .ogg or .mp3 file name"));
        }
        let path = dir.join("assets").join(name);
        let size = std::fs::metadata(&path)
            .map_err(|e| format!("{name}: {e}"))?
            .len();
        if size > MAX_BYTES {
            return Err(format!("{name}: larger than 5 MB"));
        }
        let bytes: Arc<[u8]> = std::fs::read(&path)
            .map_err(|e| format!("{name}: {e}"))?
            .into();
        self.files.insert(name.into(), bytes.clone());
        Ok(bytes)
    }

    /// Starts a sound. Without an audio device the game just stays silent.
    pub fn play(&mut self, dir: &Path, name: &str) -> Result<(), String> {
        let now = Instant::now();
        if self.started.get(name).is_some_and(|t| now - *t < REPEAT) {
            return Ok(());
        }
        let bytes = self.file(dir, name)?;
        let source = Decoder::try_from(Cursor::new(bytes)).map_err(|e| format!("{name}: {e}"))?;
        self.started.insert(name.into(), now);
        let device = self.device.get_or_insert_with(|| {
            let mut device = DeviceSinkBuilder::open_default_sink().ok()?;
            device.log_on_drop(false);
            Some(device)
        });
        if let Some(device) = device {
            device.mixer().add(source);
        }
        Ok(())
    }
}

/// A short two note chime as a WAV file, for the starter project.
pub fn chime() -> Vec<u8> {
    const RATE: u32 = 22_050;
    let samples: Vec<i16> = (0..RATE / 5)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let pitch = if t < 0.07 { 988.0 } else { 1319.0 };
            let fade = (1.0 - t * 5.0).max(0.0);
            ((std::f32::consts::TAU * pitch * t).sin() * fade * 9000.0) as i16
        })
        .collect();
    let data = samples.len() as u32 * 2;
    let mut wav = Vec::with_capacity(data as usize + 44);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    // PCM, one channel.
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data.to_le_bytes());
    for sample in samples {
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    wav
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chime_decodes_and_names_stay_inside_assets() {
        let samples = Decoder::try_from(Cursor::new(chime())).unwrap().count();
        assert_eq!(samples, 22_050 / 5);
        assert!(valid_name("coin.wav") && valid_name("a.OGG"));
        assert!(!valid_name("../coin.wav") && !valid_name("coin.txt") && !valid_name(".wav"));
    }
}
