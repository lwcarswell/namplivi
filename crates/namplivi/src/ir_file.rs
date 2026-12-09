//! Reading an impulse response file: its sound's format and its fingerprint. No engine is created
//! and no device touched.
//!
//! The engine reads the file again when it loads it, and checks its fingerprint.

use std::path::Path;

use namplivi_core::impulse::{ImpulseResponseAsset, MAX_BYTES, invalid_text, wav_format};
use sha2::{Digest, Sha256};

/// The impulse response the file at `path` would be, or why it cannot be one.
pub fn inspect(path: &Path) -> Result<ImpulseResponseAsset, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES as u64 {
        return Err(invalid_text());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let format = wav_format(&bytes).map_err(|_| invalid_text())?;
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    Ok(ImpulseResponseAsset {
        path: full.display().to_string(),
        sha256: Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
        sample_rate: format.sample_rate,
        channels: format.channels,
        frames: format.frames,
        cabinet: format.cabinet,
    })
}

/// A mono 16-bit WAV at `rate` holding `samples`: the tests' impulse responses.
#[cfg(test)]
pub fn wav(rate: u32, samples: &[i16]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + data).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(rate.to_le_bytes());
    bytes.extend((rate * 2).to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(data.to_le_bytes());
    for sample in samples {
        bytes.extend(sample.to_le_bytes());
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("namplivi-ir-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_wav_file_gives_its_full_path_fingerprint_and_format() {
        let dir = folder("valid");
        let path = dir.join("v30.wav");
        let bytes = wav(48_000, &[16_384, 0, -8192]);
        std::fs::write(&path, &bytes).unwrap();
        let asset = inspect(&path).unwrap();
        assert_eq!(asset.path, path.display().to_string());
        // The engine checks it again: what matters here is its form and that it follows the content.
        assert_eq!(asset.sha256.len(), 64);
        assert_eq!(asset.sha256, asset.sha256.to_lowercase());
        assert_eq!(
            (asset.sample_rate, asset.channels, asset.frames),
            (48_000, 1, 3)
        );
        std::fs::write(&path, wav(48_000, &[16_384, 0, -8191])).unwrap();
        assert_ne!(inspect(&path).unwrap().sha256, asset.sha256);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_not_a_usable_wav_says_what_is_required() {
        // The locale is global: both sides of the comparison must be read in the same one.
        namplivi_core::text::with_locale("en", || {
            let dir = folder("invalid");
            let path = dir.join("notes.wav");
            std::fs::write(&path, "not a sound").unwrap();
            assert_eq!(inspect(&path), Err(invalid_text()));
            assert!(inspect(&dir.join("missing.wav")).is_err());
            let _ = std::fs::remove_dir_all(&dir);
        });
    }
}
