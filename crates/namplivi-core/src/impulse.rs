//! The impulse response of a block: the WAV file of a cabinet, convolved after the NAM model, or
//! the one a convolution block plays. Its WAV rules are the engine's (`engine/ir_asset.h`).
//!
//! Reading the file and its fingerprint is the application's business; what makes a WAV usable,
//! and what is said about it, lives here.

use crate::block_types::type_label;
use crate::chain::{MAX_NAME, Processor, checked_name};
use crate::model::decimal;
use crate::text::{fill, t};

/// The largest impulse response file the engine reads: the longest at 192 kHz, stereo, 32-bit.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
/// The longest impulse response the engine plays, at its own rate, once its final silence is cut.
pub const MAX_SECONDS: u32 = 20;
/// A response ends at its last frame where a channel's magnitude exceeds this share of the file's
/// peak, -90 dB; the engine cuts at the same frame, so it compares the same 32-bit floats.
const SILENCE_RATIO: f64 = 3.162_277_660_168_379_5e-5;
const MIN_BYTES: usize = 44;
const MIN_RATE: u32 = 8000;
const MAX_RATE: u32 = 192_000;
/// A `fmt ` whose sample format is the sub-format GUID's first two bytes, PCM (1) or float (3)
/// when the GUID ends with these twelve bytes.
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;
const KSDATAFORMAT_GUID_TAIL: [u8; 12] = [0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71];

/// What a block remembers of its impulse response. The engine reads the file again when it loads
/// it and checks the fingerprint, so a file changed since it was chosen is refused.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ImpulseResponseAsset {
    pub path: String,
    /// SHA-256 of the file's content, in lower-case hexadecimal.
    pub sha256: String,
    pub sample_rate: u32,
    pub channels: u32,
    pub frames: u32,
    /// Whether the response is a cabinet's, which replaces the sound, rather than a room's or a
    /// reverb's, which adds to it: [`wav_format`] decides it from the samples. A new convolution
    /// block's mix and the engine's level law follow it.
    pub cabinet: bool,
}

impl ImpulseResponseAsset {
    pub fn duration_seconds(&self) -> f64 {
        f64::from(self.frames) / f64::from(self.sample_rate)
    }
}

/// A cabinet's response has this share of its energy, summed over its channels, within its first
/// [`CABINET_WINDOW_MS`]; a room's or a reverb's does not, whatever the file's length. A cabinet
/// file padded with silence stays a cabinet, and a short room stays a room.
const CABINET_ENERGY_SHARE: f64 = 0.99;
const CABINET_WINDOW_MS: u64 = 100;

/// What a usable WAV says about its sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WavFormat {
    pub sample_rate: u32,
    pub channels: u32,
    pub frames: u32,
    /// See [`ImpulseResponseAsset::cabinet`].
    pub cabinet: bool,
}

/// Whether the engine plays a sound of this shape as an impulse response. A WAV and a saved project
/// are both held to it, so a project saved with a block's response always opens again.
pub fn admitted(sample_rate: u32, channels: u32, frames: u32) -> bool {
    (1..=2).contains(&channels)
        && (MIN_RATE..=MAX_RATE).contains(&sample_rate)
        && frames >= 1
        && u64::from(frames) <= u64::from(MAX_SECONDS) * u64::from(sample_rate)
}

/// A file the engine would refuse as an impulse response; [`invalid_text`] says why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invalid;

/// What the WAV `bytes` hold, if the engine can play them as an impulse response: RIFF PCM 16, 24
/// or 32 bits or float32, plain or extensible with every bit valid, 1 or 2 channels, 8 to 192 kHz,
/// up to [`MAX_BYTES`], every float sample finite, and up to [`MAX_SECONDS`] once its final
/// silence is cut. The frames and the cabinet decision are the cut response's; a silent file
/// keeps one frame.
pub fn wav_format(bytes: &[u8]) -> Result<WavFormat, Invalid> {
    let require = |valid: bool| if valid { Ok(()) } else { Err(Invalid) };
    let u16_at = |p: usize| u16::from_le_bytes([bytes[p], bytes[p + 1]]);
    let u32_at =
        |p: usize| u32::from_le_bytes([bytes[p], bytes[p + 1], bytes[p + 2], bytes[p + 3]]);
    require((MIN_BYTES..=MAX_BYTES).contains(&bytes.len()))?;
    require(
        &bytes[0..4] == b"RIFF"
            && &bytes[8..12] == b"WAVE"
            && u32_at(4) as usize == bytes.len() - 8,
    )?;
    let mut format: Option<(u16, u32, u32, u16)> = None;
    let mut data: Option<(usize, usize)> = None;
    let mut offset = 12;
    while offset < bytes.len() {
        let header = bytes.len() - offset >= 8;
        let size = if header {
            u32_at(offset + 4) as usize
        } else {
            0
        };
        let start = offset + 8;
        // Some writers leave out the pad byte after odd data, so the next chunk starts a byte
        // early and reads as garbage; past a complete data chunk, what does not fit is ignored.
        if data.is_some() && (!header || start + size > bytes.len()) {
            break;
        }
        require(header && start + size <= bytes.len())?;
        match &bytes[offset..offset + 4] {
            b"fmt " => {
                require(format.is_none() && (size == 16 || size >= 18))?;
                let extension = if size >= 18 { u16_at(start + 16) } else { 0 };
                let kind = match u16_at(start) {
                    WAVE_FORMAT_EXTENSIBLE => {
                        require(
                            extension >= 22
                                && 18 + usize::from(extension) <= size
                                && u16_at(start + 18) == u16_at(start + 14)
                                && u16_at(start + 26) == 0
                                && bytes[start + 28..start + 40] == KSDATAFORMAT_GUID_TAIL,
                        )?;
                        u16_at(start + 24)
                    }
                    kind => {
                        require(extension == 0)?;
                        kind
                    }
                };
                let channels = u32::from(u16_at(start + 2));
                let rate = u32_at(start + 4);
                let align = u16_at(start + 12);
                let bits = u16_at(start + 14);
                require(
                    (1..=2).contains(&channels)
                        && (MIN_RATE..=MAX_RATE).contains(&rate)
                        && ((kind == 1 && matches!(bits, 16 | 24 | 32))
                            || (kind == 3 && bits == 32))
                        && u32::from(align) == channels * u32::from(bits / 8)
                        && u32_at(start + 8) == rate * u32::from(align),
                )?;
                format = Some((kind, channels, rate, align));
            }
            b"data" => {
                require(data.is_none() && size > 0)?;
                data = Some((start, size));
            }
            _ => {}
        }
        offset = start + size + (size & 1);
    }
    let ((kind, channels, rate, align), (start, size)) = format.zip(data).ok_or(Invalid)?;
    require(size % usize::from(align) == 0)?;
    if kind == 3 {
        require(
            bytes[start..start + size]
                .as_chunks::<4>()
                .0
                .iter()
                .all(|s| f32::from_le_bytes(*s).is_finite()),
        )?;
    }
    let width = usize::from(align) / channels as usize;
    // The engine's 32-bit float of each sample, so that both cut at the same frame.
    let sample = |s: &[u8]| -> f32 {
        match (kind, width) {
            (3, _) => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
            (_, 2) => f32::from(i16::from_le_bytes([s[0], s[1]])) / 32_768.0,
            (_, 3) => (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 / 8_388_608.0,
            _ => i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
        }
    };
    let all = &bytes[start..start + size];
    let peak = all
        .chunks_exact(width)
        .map(|s| sample(s).abs())
        .fold(0f32, f32::max);
    let threshold = f64::from(peak) * SILENCE_RATIO;
    let sounding = all
        .chunks_exact(usize::from(align))
        .rposition(|frame| {
            frame
                .chunks_exact(width)
                .any(|s| f64::from(sample(s).abs()) > threshold)
        })
        .map_or(1, |last| last + 1);
    let frames = u32::try_from(sounding).map_err(|_| Invalid)?;
    require(admitted(rate, channels, frames))?;
    // In whole numbers: the frames before 100 ms, at every rate.
    let window = (u64::from(rate) * CABINET_WINDOW_MS).div_ceil(1000) as usize;
    let (mut early, mut total) = (0.0, 0.0);
    for (frame, bytes) in all
        .chunks_exact(usize::from(align))
        .take(sounding)
        .enumerate()
    {
        let energy: f64 = bytes
            .chunks_exact(width)
            .map(|s| f64::from(sample(s)).powi(2))
            .sum();
        total += energy;
        if frame < window {
            early += energy;
        }
    }
    Ok(WavFormat {
        sample_rate: rate,
        channels,
        frames,
        cabinet: early >= CABINET_ENERGY_SHARE * total,
    })
}

/// A mono 16-bit WAV at `rate` holding `samples`, for the tests.
#[cfg(test)]
pub(crate) fn mono_wav(rate: u32, samples: &[i16]) -> Vec<u8> {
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

/// Why a file is not a usable impulse response.
pub fn invalid_text() -> String {
    fill(
        &t(
            "Invalid IR WAV: RIFF PCM 16/24/32 or float32, 1–2 channels, 8–192 kHz, up to {0} seconds and {1} MiB required.",
        ),
        &[
            &MAX_SECONDS.to_string(),
            &(MAX_BYTES / (1024 * 1024)).to_string(),
        ],
    )
}

/// What the application says once an impulse response is set on a block.
pub fn chosen_text(asset: &ImpulseResponseAsset) -> String {
    let file = asset.path.rsplit(['\\', '/']).next().unwrap_or(&asset.path);
    fill(
        &t("Impulse response set on the block: {0}. {1} Hz, {2} channels, {3} second(s)."),
        &[
            file,
            &asset.sample_rate.to_string(),
            &asset.channels.to_string(),
            &decimal(asset.duration_seconds()),
        ],
    )
}

/// What the browser's details say of an impulse response file.
pub fn details(asset: &ImpulseResponseAsset) -> String {
    fill(
        &t(
            "File: {0}\nSample rate: {1} Hz\nChannels: {2}\nDuration: {3} second(s)\nSHA-256 fingerprint: {4}",
        ),
        &[
            &asset.path,
            &asset.sample_rate.to_string(),
            &asset.channels.to_string(),
            &decimal(asset.duration_seconds()),
            &asset.sha256,
        ],
    )
}

/// The name a convolution block takes from the file `path` it plays: the file's name without its
/// extension, cut to the longest name a block may have. A file named by its extension alone
/// gives the type's name.
pub fn block_name(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let stem = match file.rfind('.') {
        Some(dot) => &file[..dot],
        None => file,
    };
    let name: String = stem.trim().chars().take(MAX_NAME).collect();
    match checked_name(&name) {
        Ok(name) => name,
        Err(_) => type_label(Processor::Convolution),
    }
}

/// What the application says once the impulse response is taken off a block.
pub fn removed_text() -> String {
    t("Impulse response removed from the block.")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_convolution_block_is_named_after_its_file_without_the_extension() {
        assert_eq!(
            super::block_name("C:\\IR\\Reverbe V-Amp - Small Room - stereo.wav"),
            "Reverbe V-Amp - Small Room - stereo"
        );
        assert_eq!(
            super::block_name("D:/ir/Baffle JC-120.v2.WAV"),
            "Baffle JC-120.v2"
        );
        assert_eq!(super::block_name("C:\\IR\\room"), "room");
        let long = format!("C:\\IR\\{}.wav", "é".repeat(130));
        assert_eq!(super::block_name(&long), "é".repeat(120));
        crate::text::with_locale("fr", || {
            assert_eq!(super::block_name("C:\\IR\\.wav"), "Convolution");
            assert_eq!(super::block_name("C:\\IR\\   .wav"), "Convolution");
        });
    }

    use super::*;

    /// A RIFF WAVE of `frames` frames: `format` 1 (PCM) or 3 (float), `bits` per sample, every
    /// byte 1, so that every frame sounds as loud as the others and none is cut.
    fn wav(format: u16, channels: u16, rate: u32, bits: u16, frames: u32) -> Vec<u8> {
        let align = channels * (bits / 8);
        let data = frames * u32::from(align);
        let mut bytes = Vec::new();
        bytes.extend(b"RIFF");
        bytes.extend((4 + 24 + 8 + data).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(format.to_le_bytes());
        bytes.extend(channels.to_le_bytes());
        bytes.extend(rate.to_le_bytes());
        bytes.extend((rate * u32::from(align)).to_le_bytes());
        bytes.extend(align.to_le_bytes());
        bytes.extend(bits.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(data.to_le_bytes());
        bytes.resize(bytes.len() + data as usize, 1);
        bytes
    }

    #[test]
    fn a_pcm_or_float_wav_of_one_or_two_channels_says_its_rate_channels_and_frames() {
        assert_eq!(
            wav_format(&wav(1, 1, 48_000, 16, 4800)),
            Ok(WavFormat {
                sample_rate: 48_000,
                channels: 1,
                frames: 4800,
                cabinet: true,
            })
        );
        assert_eq!(
            wav_format(&wav(1, 2, 44_100, 24, 100)).map(|f| (f.channels, f.frames)),
            Ok((2, 100))
        );
        assert!(wav_format(&wav(1, 1, 96_000, 32, 10)).is_ok());
        assert!(wav_format(&wav(3, 2, 192_000, 32, 10)).is_ok());
    }

    #[test]
    fn an_impulse_response_of_twenty_seconds_is_accepted_and_a_longer_one_refused_with_its_reason()
    {
        assert_eq!(
            wav_format(&wav(1, 2, 48_000, 24, 20 * 48_000)).map(|f| f.frames),
            Ok(960_000)
        );
        // The largest format at its longest: 192 kHz, stereo, 32-bit float.
        let largest = wav(3, 2, 192_000, 32, 20 * 192_000);
        assert!(largest.len() <= MAX_BYTES);
        assert_eq!(wav_format(&largest).map(|f| f.frames), Ok(3_840_000));
        assert!(wav_format(&wav(1, 1, 8000, 16, 160_000)).is_ok());
        assert_eq!(wav_format(&wav(1, 1, 8000, 16, 160_001)), Err(Invalid));
        assert_eq!(
            wav_format(&wav(1, 2, 48_000, 24, 20 * 48_000 + 1)),
            Err(Invalid)
        );
        crate::text::with_locale("fr", || {
            assert_eq!(
                invalid_text(),
                "WAV d’IR invalide : RIFF PCM 16/24/32 ou float32, 1 à 2 canaux, 8 à 192 kHz, au plus 20 secondes et 32 Mio requis."
            );
        });
    }

    /// A float32 WAV at `rate` of `channels` holding the interleaved `samples`.
    fn float_wav(channels: u16, rate: u32, samples: &[f32]) -> Vec<u8> {
        let frames = samples.len() as u32 / u32::from(channels);
        let mut bytes = wav(3, channels, rate, 32, frames);
        let start = bytes.len() - samples.len() * 4;
        for (i, sample) in samples.iter().enumerate() {
            bytes[start + 4 * i..start + 4 * i + 4].copy_from_slice(&sample.to_le_bytes());
        }
        bytes
    }

    /// -90 dB under a peak of 1 is 3.1623e-5: these two lie just above and just below it.
    const ABOVE: f32 = 3.17e-5;
    const BELOW: f32 = 3.15e-5;

    #[test]
    fn a_response_ends_at_its_last_sample_above_90_db_under_its_peak() {
        let mut mono = vec![0f32; 48_000];
        mono[0] = 1.0;
        mono[1000] = ABOVE;
        mono[2000] = BELOW;
        mono[47_999] = -BELOW;
        assert_eq!(
            wav_format(&float_wav(1, 48_000, &mono)).map(|f| f.frames),
            Ok(1001),
            "mono"
        );
        mono[2000] = -ABOVE;
        assert_eq!(
            wav_format(&float_wav(1, 48_000, &mono)).map(|f| f.frames),
            Ok(2001),
            "a negative sample counts by its magnitude"
        );
        // The peak of one channel sets the threshold of both, and the later of the two ends it.
        let mut stereo = vec![0f32; 2 * 48_000];
        stereo[0] = -1.0;
        stereo[2 * 1000] = ABOVE;
        stereo[2 * 3000 + 1] = ABOVE;
        stereo[2 * 4000 + 1] = BELOW;
        assert_eq!(
            wav_format(&float_wav(2, 48_000, &stereo)).map(|f| f.frames),
            Ok(3001),
            "stereo, the right side last"
        );
        stereo[2 * 3000 + 1] = 0.0;
        assert_eq!(
            wav_format(&float_wav(2, 48_000, &stereo)).map(|f| f.frames),
            Ok(1001),
            "stereo, the left side last"
        );
        // A 16-bit file whose last sound is a single step of its smallest value.
        let mut pcm = vec![0i16; 4800];
        pcm[0] = 30_000;
        pcm[100] = 1;
        assert_eq!(
            wav_format(&mono_wav(48_000, &pcm)).map(|f| f.frames),
            Ok(101),
            "16-bit"
        );
    }

    #[test]
    fn a_silent_response_keeps_one_frame() {
        assert_eq!(
            wav_format(&mono_wav(48_000, &[0; 48_000])).map(|f| f.frames),
            Ok(1)
        );
        assert_eq!(
            wav_format(&float_wav(2, 44_100, &[0.0; 2 * 1000])).map(|f| f.frames),
            Ok(1)
        );
    }

    #[test]
    fn the_twenty_seconds_are_counted_after_the_cut() {
        // 25 seconds at 8 kHz whose sound ends where each case says.
        let sounding = |frames: usize| {
            let mut samples = vec![0i16; 25 * 8000];
            samples[0] = 20_000;
            samples[frames - 1] = 100;
            wav_format(&mono_wav(8000, &samples)).map(|f| f.frames)
        };
        assert_eq!(sounding(3 * 8000), Ok(24_000), "sound ending at 3 s");
        assert_eq!(sounding(15 * 8000), Ok(120_000), "sound ending at 15 s");
        assert_eq!(sounding(20 * 8000), Ok(160_000), "sound ending at 20 s");
        assert_eq!(sounding(20 * 8000 + 1), Err(Invalid), "a frame past 20 s");
    }

    #[test]
    fn a_file_over_32_mib_is_refused_whatever_its_sound() {
        // A short sound padded past the size limit with silence.
        let mut samples = vec![0i16; (MAX_BYTES - 44) / 2];
        samples[0] = 1000;
        assert_eq!(
            wav_format(&mono_wav(192_000, &samples)).map(|f| f.frames),
            Ok(1),
            "exactly 32 MiB"
        );
        samples.push(0);
        assert_eq!(
            wav_format(&mono_wav(192_000, &samples)),
            Err(Invalid),
            "a sample more"
        );
    }

    /// A strong first sample, then `amplitude` at frame `at`, then nothing.
    fn two_taps(at: usize, amplitude: i16) -> Vec<i16> {
        let mut samples = vec![0; at + 1];
        samples[0] = 10_000;
        samples[at] = amplitude;
        samples
    }

    fn decided(rate: u32, samples: &[i16]) -> bool {
        wav_format(&mono_wav(rate, samples)).unwrap().cabinet
    }

    #[test]
    fn a_cabinet_has_99_percent_of_its_energy_within_100_ms() {
        // 1 % of the total after 100 ms is a second tap of about 1005 after a first of 10000.
        assert!(
            decided(48_000, &two_taps(4800, 995)),
            "under 1 % from 100 ms on"
        );
        assert!(
            !decided(48_000, &two_taps(4800, 1010)),
            "over 1 % from 100 ms on"
        );
        assert!(
            decided(48_000, &two_taps(4799, 10_000)),
            "all before 100 ms"
        );
        assert!(
            decided(44_100, &two_taps(4409, 10_000)),
            "all before 100 ms at 44.1 kHz"
        );
        assert!(
            !decided(44_100, &two_taps(4410, 10_000)),
            "half at 100 ms at 44.1 kHz"
        );
        assert!(
            decided(48_000, &[0; 48_000]),
            "a silent file keeps the cabinet's law"
        );
    }

    #[test]
    fn a_cabinet_padded_with_silence_stays_a_cabinet_and_a_short_room_is_a_room() {
        // A cabinet's 2 ms, then silence up to 731 ms.
        let mut padded: Vec<i16> = (0..96)
            .map(|i| (20_000.0 * (-0.05 * f64::from(i)).exp()) as i16)
            .collect();
        padded.resize(35_088, 0);
        let format = wav_format(&mono_wav(48_000, &padded)).unwrap();
        assert!(
            format.frames == 96 && format.cabinet,
            "a padded cabinet, its silence cut"
        );
        // A room of 400 ms, its energy spread evenly.
        let room: Vec<i16> = (0..19_200)
            .map(|i| if i % 2 == 0 { 3000 } else { -3000 })
            .collect();
        let format = wav_format(&mono_wav(48_000, &room)).unwrap();
        assert!(format.frames < 24_000 && !format.cabinet, "a short room");
    }

    #[test]
    fn what_the_engine_would_refuse_is_refused_before_it_is_set() {
        for (what, bytes) in [
            ("8-bit", wav(1, 1, 48_000, 8, 100)),
            ("float64", wav(3, 1, 48_000, 64, 100)),
            ("3 channels", wav(1, 3, 48_000, 16, 100)),
            ("7 kHz", wav(1, 1, 7000, 16, 100)),
            ("193 kHz", wav(1, 1, 193_000, 16, 100)),
            ("over 20 seconds", wav(1, 1, 8000, 16, 160_001)),
            ("no frame", wav(1, 1, 48_000, 16, 0)),
            ("not a WAV", b"RIFX".repeat(20)),
            ("too short", b"RIFF".to_vec()),
        ] {
            assert_eq!(wav_format(&bytes), Err(Invalid), "{what}");
        }
        let mut truncated = wav(1, 1, 48_000, 16, 100);
        truncated.pop();
        assert_eq!(wav_format(&truncated), Err(Invalid), "truncated");
        let mut infinite = wav(3, 1, 48_000, 32, 4);
        let end = infinite.len();
        infinite[end - 4..].copy_from_slice(&f32::INFINITY.to_le_bytes());
        assert_eq!(wav_format(&infinite), Err(Invalid), "a sample not finite");
        // A valid sound padded past the size limit by a chunk nobody reads.
        let mut big = wav(1, 1, 48_000, 16, 100);
        big.extend(b"junk");
        big.extend((MAX_BYTES as u32).to_le_bytes());
        big.resize(big.len() + MAX_BYTES, 0);
        let riff = (big.len() - 8) as u32;
        big[4..8].copy_from_slice(&riff.to_le_bytes());
        assert_eq!(wav_format(&big), Err(Invalid), "over the size limit");
    }

    #[test]
    fn an_unknown_chunk_is_skipped_with_its_padding() {
        let mut bytes = wav(1, 1, 48_000, 16, 10);
        let mut list = b"LIST".to_vec();
        list.extend(3u32.to_le_bytes());
        list.extend([1, 2, 3, 0]);
        bytes.splice(12..12, list);
        let riff = (bytes.len() - 8) as u32;
        bytes[4..8].copy_from_slice(&riff.to_le_bytes());
        assert_eq!(wav_format(&bytes).map(|f| f.frames), Ok(10));
    }

    /// A RIFF WAVE of `chunks` in order, each padded to an even size.
    fn riff(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut bytes = b"RIFF\0\0\0\0WAVE".to_vec();
        for (tag, body) in chunks {
            bytes.extend(*tag);
            bytes.extend((body.len() as u32).to_le_bytes());
            bytes.extend(*body);
            if body.len() % 2 == 1 {
                bytes.push(0);
            }
        }
        let riff = (bytes.len() - 8) as u32;
        bytes[4..8].copy_from_slice(&riff.to_le_bytes());
        bytes
    }

    /// The 16 bytes every `fmt ` chunk starts with.
    fn fmt16(format: u16, channels: u16, rate: u32, bits: u16) -> Vec<u8> {
        let align = channels * (bits / 8);
        let mut body = Vec::new();
        body.extend(format.to_le_bytes());
        body.extend(channels.to_le_bytes());
        body.extend(rate.to_le_bytes());
        body.extend((rate * u32::from(align)).to_le_bytes());
        body.extend(align.to_le_bytes());
        body.extend(bits.to_le_bytes());
        body
    }

    /// A WAVE_FORMAT_EXTENSIBLE `fmt ` of 40 bytes whose sub-format is `sub_format` (1 PCM, 3 float).
    fn extensible(
        channels: u16,
        rate: u32,
        bits: u16,
        valid_bits: u16,
        sub_format: u16,
    ) -> Vec<u8> {
        let mut body = fmt16(0xFFFE, channels, rate, bits);
        body.extend(22u16.to_le_bytes());
        body.extend(valid_bits.to_le_bytes());
        body.extend(if channels == 1 { 4u32 } else { 3 }.to_le_bytes());
        body.extend(u32::from(sub_format).to_le_bytes());
        body.extend([0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
        body
    }

    /// 24-bit mono samples of a room: noise decaying over 400 ms at 48 kHz, an odd number of bytes.
    fn room24() -> Vec<u8> {
        let mut noise = 11u32;
        (0..19_201u32)
            .flat_map(|i| {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let value = (f64::from(noise >> 8) / 16_777_216.0 - 0.5)
                    * (-3.0 * f64::from(i) / 19_201.0).exp()
                    * 8_000_000.0;
                let bytes = (value as i32).to_le_bytes();
                [bytes[0], bytes[1], bytes[2]]
            })
            .collect()
    }

    /// The same room as stereo float32 samples, the right side halved.
    fn room_float() -> Vec<u8> {
        room24()
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|s| {
                let value = i32::from_le_bytes([0, s[0], s[1], s[2]]) as f32 / 2_147_483_648.0;
                [value, value / 2.0].into_iter().flat_map(f32::to_le_bytes)
            })
            .collect()
    }

    #[test]
    fn a_pcm_wav_with_a_40_byte_header_among_unknown_chunks_reads_as_its_simple_form() {
        let samples = room24();
        let simple = wav_format(&riff(&[
            (b"fmt ", &fmt16(1, 1, 44_100, 24)),
            (b"data", &samples),
        ]));
        assert_eq!(
            simple.map(|f| f.cabinet),
            Ok(false),
            "the simple form, a room"
        );
        let mut long = fmt16(1, 1, 44_100, 24);
        long.resize(40, 0);
        let recorder = riff(&[
            (b"JUNK", &[0; 64]),
            (b"bext", &[7; 602]),
            (b"fmt ", &long),
            (b"minf", &[1; 16]),
            (b"data", &samples),
            (b"regn", &[2; 92]),
            (b"DGDA", &[3; 5213]),
        ]);
        assert_eq!(wav_format(&recorder), simple);
    }

    #[test]
    fn an_extensible_pcm_or_float_wav_reads_as_its_simple_form() {
        let samples = room24();
        let simple = wav_format(&riff(&[
            (b"fmt ", &fmt16(1, 1, 48_000, 24)),
            (b"data", &samples),
        ]));
        assert_eq!(
            simple.map(|f| f.cabinet),
            Ok(false),
            "the simple PCM form, a room"
        );
        let pcm = riff(&[
            (b"fmt ", &extensible(1, 48_000, 24, 24, 1)),
            (b"LIST", &[4; 26]),
            (b"data", &samples),
        ]);
        assert_eq!(wav_format(&pcm), simple, "PCM 24 bits");
        let samples = room_float();
        let simple = wav_format(&riff(&[
            (b"fmt ", &fmt16(3, 2, 48_000, 32)),
            (b"data", &samples),
        ]));
        assert_eq!(
            simple.map(|f| f.cabinet),
            Ok(false),
            "the simple float form, a room"
        );
        let float = riff(&[
            (b"fmt ", &extensible(2, 48_000, 32, 32, 3)),
            (b"data", &samples),
        ]);
        assert_eq!(wav_format(&float), simple, "float 32 bits");
    }

    #[test]
    fn an_extensible_wav_of_another_sub_format_or_fewer_valid_bits_is_refused() {
        let samples = room24();
        for (what, fmt) in [
            ("A-law", extensible(1, 48_000, 24, 24, 6)),
            ("20 valid bits of 24", extensible(1, 48_000, 24, 20, 1)),
            ("no extension", fmt16(0xFFFE, 1, 48_000, 24)),
        ] {
            let bytes = riff(&[(b"fmt ", &fmt), (b"data", &samples)]);
            assert_eq!(wav_format(&bytes), Err(Invalid), "{what}");
        }
        let mut other_guid = extensible(1, 48_000, 24, 24, 1);
        other_guid[39] = 0;
        let bytes = riff(&[(b"fmt ", &other_guid), (b"data", &samples)]);
        assert_eq!(
            wav_format(&bytes),
            Err(Invalid),
            "a sub-format outside the PCM family"
        );
    }

    #[test]
    fn odd_data_without_its_pad_byte_then_a_cut_chunk_reads_as_the_data_alone() {
        let samples = room24();
        let simple = wav_format(&riff(&[
            (b"fmt ", &fmt16(1, 1, 48_000, 24)),
            (b"data", &samples),
        ]));
        assert_eq!(
            simple.map(|f| f.cabinet),
            Ok(false),
            "the simple form, a room"
        );
        let mut bytes = riff(&[(b"fmt ", &fmt16(1, 1, 48_000, 24))]);
        bytes.extend(b"data");
        bytes.extend((samples.len() as u32).to_le_bytes());
        bytes.extend(&samples);
        let unpadded = bytes.len();
        // The chunk a pedal writes right after its odd data, its size past the file's end.
        bytes.extend(b"LGWV");
        bytes.extend(1000u32.to_le_bytes());
        bytes.extend([5; 244]);
        let riff = (bytes.len() - 8) as u32;
        bytes[4..8].copy_from_slice(&riff.to_le_bytes());
        assert_eq!(
            wav_format(&bytes),
            simple,
            "a misaligned chunk after the data"
        );
        bytes.truncate(unpadded);
        let riff = (bytes.len() - 8) as u32;
        bytes[4..8].copy_from_slice(&riff.to_le_bytes());
        assert_eq!(
            wav_format(&bytes),
            simple,
            "the data last, without its pad byte"
        );
        let mut cut = bytes[..unpadded - 1].to_vec();
        let riff = (cut.len() - 8) as u32;
        cut[4..8].copy_from_slice(&riff.to_le_bytes());
        assert_eq!(wav_format(&cut), Err(Invalid), "data cut short");
    }

    #[test]
    fn the_announcement_says_the_file_its_rate_channels_and_length() {
        let asset = ImpulseResponseAsset {
            path: "C:\\cabs\\v30.wav".into(),
            sha256: "0".repeat(64),
            sample_rate: 48_000,
            channels: 2,
            frames: 12_000,
            cabinet: true,
        };
        crate::text::with_locale("en", || {
            assert_eq!(
                chosen_text(&asset),
                "Impulse response set on the block: v30.wav. 48000 Hz, 2 channels, 0.25 second(s)."
            );
        });
        crate::text::with_locale("fr", || {
            assert_eq!(
                chosen_text(&asset),
                "Réponse impulsionnelle associée au bloc : v30.wav. 48000 Hz, 2 canaux, 0,25 seconde(s)."
            );
        });
    }
}
