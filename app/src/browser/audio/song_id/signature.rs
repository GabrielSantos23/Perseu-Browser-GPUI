//! Shazam's audio signature, made from 16 kHz mono samples.
//!
//! Adapted from SongRec's `fingerprinting/algorithm.rs` and
//! `signature_format.rs` (<https://github.com/marin-m/SongRec>, GPL-3.0+,
//! by Marin M.), itself a port of Shazam's own algorithm. The peak search is
//! kept step for step: Shazam matches against exactly these numbers.

use std::collections::BTreeMap;

use chfft::RFft1D;

pub const SAMPLE_RATE: u32 = 16_000;

/// One spectral peak, as Shazam stores it.
struct Peak {
    fft_pass: u32,
    magnitude: u16,
    frequency_bin: u16,
}

/// The four frequency bands Shazam keeps peaks for, by their id in the format.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Band {
    Hz250To520 = 0,
    Hz520To1450 = 1,
    Hz1450To3500 = 2,
    Hz3500To5500 = 3,
}

/// A signature of `samples` samples: the peaks, band by band.
pub struct Signature {
    samples: u32,
    bands: BTreeMap<Band, Vec<Peak>>,
}

impl Signature {
    /// The signature of `samples`, 16-bit mono at [`SAMPLE_RATE`].
    pub fn of(samples: &[i16]) -> Self {
        let mut generator = Generator::new(samples.len() as u32);
        for chunk in samples.as_chunks::<128>().0 {
            generator.do_fft(chunk);
            generator.do_peak_spreading();
            generator.spread_ffts_done += 1;
            if generator.spread_ffts_done >= 46 {
                generator.do_peak_recognition();
            }
        }
        generator.signature
    }

    /// How long the signed audio lasts, in milliseconds.
    pub fn duration_ms(&self) -> u32 {
        (self.samples as f32 / SAMPLE_RATE as f32 * 1000.) as u32
    }

    /// The signature as Shazam's request carries it.
    pub fn to_uri(&self) -> String {
        use base64::Engine as _;
        format!(
            "data:audio/vnd.shazam.sig;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(self.to_binary())
        )
    }

    fn to_binary(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let put = |out: &mut Vec<u8>, value: u32| out.extend_from_slice(&value.to_le_bytes());
        put(&mut out, 0xcafe2580); // magic
        put(&mut out, 0); // crc32, written below
        put(&mut out, 0); // size after the 48-byte header, written below
        put(&mut out, 0x94119c00); // magic
        for _ in 0..3 {
            put(&mut out, 0);
        }
        put(&mut out, 3 << 27); // 16 kHz
        for _ in 0..2 {
            put(&mut out, 0);
        }
        put(&mut out, self.samples + (SAMPLE_RATE as f32 * 0.24) as u32);
        put(&mut out, (15 << 19) + 0x40000);
        put(&mut out, 0x40000000);
        put(&mut out, 0); // size after the header again, written below

        for (band, peaks) in &self.bands {
            let mut encoded = Vec::new();
            let mut pass = 0;
            for peak in peaks {
                if peak.fft_pass - pass >= 255 {
                    encoded.push(0xff);
                    encoded.extend_from_slice(&peak.fft_pass.to_le_bytes());
                    pass = peak.fft_pass;
                }
                encoded.push((peak.fft_pass - pass) as u8);
                encoded.extend_from_slice(&peak.magnitude.to_le_bytes());
                encoded.extend_from_slice(&peak.frequency_bin.to_le_bytes());
                pass = peak.fft_pass;
            }
            put(&mut out, 0x60030040 + *band as u32);
            put(&mut out, encoded.len() as u32);
            let padding = (4 - encoded.len() % 4) % 4;
            out.extend_from_slice(&encoded);
            out.extend(std::iter::repeat_n(0, padding));
        }

        let size = (out.len() - 48) as u32;
        out[8..12].copy_from_slice(&size.to_le_bytes());
        out[52..56].copy_from_slice(&size.to_le_bytes());
        let crc = crc32fast::hash(&out[8..]);
        out[4..8].copy_from_slice(&crc.to_le_bytes());
        out
    }
}

struct Generator {
    ring: Vec<i16>,
    ring_index: usize,
    window: Vec<f32>,
    reordered: Vec<f32>,
    ffts: Vec<Vec<f32>>,
    ffts_index: usize,
    fft: RFft1D<f32>,
    spread: Vec<Vec<f32>>,
    spread_index: usize,
    spread_ffts_done: u32,
    signature: Signature,
}

impl Generator {
    fn new(samples: u32) -> Self {
        // numpy.hanning(2050)[1:-1], as SongRec's table holds it.
        let window = (1..=2048)
            .map(|n| 0.5 - 0.5 * (2. * std::f64::consts::PI * n as f64 / 2049.).cos())
            .map(|w| w as f32)
            .collect();
        Self {
            ring: vec![0; 2048],
            ring_index: 0,
            window,
            reordered: vec![0.; 2048],
            ffts: vec![vec![0.; 1025]; 256],
            ffts_index: 0,
            fft: RFft1D::new(2048),
            spread: vec![vec![0.; 1025]; 256],
            spread_index: 0,
            spread_ffts_done: 0,
            signature: Signature {
                samples,
                bands: BTreeMap::new(),
            },
        }
    }

    fn do_fft(&mut self, chunk: &[i16]) {
        self.ring[self.ring_index..self.ring_index + 128].copy_from_slice(chunk);
        self.ring_index = (self.ring_index + 128) & 2047;
        for (index, multiplier) in self.window.iter().enumerate() {
            self.reordered[index] = self.ring[(index + self.ring_index) & 2047] as f32 * multiplier;
        }
        let complex = self.fft.forward(&self.reordered);
        let out = &mut self.ffts[self.ffts_index];
        for (index, value) in complex.iter().take(1025).enumerate() {
            out[index] = ((value.re.powi(2) + value.im.powi(2)) / (1 << 17) as f32).max(1e-10);
        }
        self.ffts_index = (self.ffts_index + 1) & 255;
    }

    fn do_peak_spreading(&mut self) {
        let last = &self.ffts[(self.ffts_index + 255) & 255];
        let spread = &mut self.spread[self.spread_index];
        spread.copy_from_slice(last);
        for position in 0..=1022 {
            spread[position] = spread[position]
                .max(spread[position + 1])
                .max(spread[position + 2]);
        }
        let copy = spread.clone();
        for position in 0..=1024 {
            for former in [1, 3, 6] {
                let older = &mut self.spread[(self.spread_index + 256 - former) & 255];
                older[position] = older[position].max(copy[position]);
            }
        }
        self.spread_index = (self.spread_index + 1) & 255;
    }

    fn do_peak_recognition(&mut self) {
        let fft_46 = &self.ffts[(self.ffts_index + 256 - 46) & 255];
        let spread_49 = &self.spread[(self.spread_index + 256 - 49) & 255];
        for bin in 10..=1014 {
            if fft_46[bin] < 1. / 64. || fft_46[bin] < spread_49[bin - 1] {
                continue;
            }
            // A local maximum in frequency...
            let mut neighbours = 0f32;
            for offset in [-10i32, -7, -4, -3, 1, 2, 5, 8] {
                neighbours = neighbours.max(spread_49[(bin as i32 + offset) as usize]);
            }
            if fft_46[bin] <= neighbours {
                continue;
            }
            // ...and in time.
            for offset in [
                -53i32, -45, 165, 172, 179, 186, 193, 200, 214, 221, 228, 235, 242, 249,
            ] {
                let other = &self.spread[((self.spread_index as i32 + offset) & 255) as usize];
                neighbours = neighbours.max(other[bin - 1]);
            }
            if fft_46[bin] <= neighbours {
                continue;
            }
            let magnitude = |value: f32| value.ln().max(1. / 64.) * 1477.3 + 6144.;
            let (here, before, after) = (
                magnitude(fft_46[bin]),
                magnitude(fft_46[bin - 1]),
                magnitude(fft_46[bin + 1]),
            );
            let variation_1 = here * 2. - before - after;
            let variation_2 = (after - before) * 32. / variation_1;
            let frequency_bin = ((bin as i32 * 64) + variation_2 as i32) as u16;
            let hz = frequency_bin as f32 * (16000. / 2. / 1024. / 64.);
            let band = match hz as i32 {
                250..=519 => Band::Hz250To520,
                520..=1449 => Band::Hz520To1450,
                1450..=3499 => Band::Hz1450To3500,
                3500..=5500 => Band::Hz3500To5500,
                _ => continue,
            };
            self.signature.bands.entry(band).or_default().push(Peak {
                fft_pass: self.spread_ffts_done - 46,
                magnitude: here as u16,
                frequency_bin,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chord with a beat: enough peaks to fill every band.
    fn tones(seconds: usize) -> Vec<i16> {
        (0..SAMPLE_RATE as usize * seconds)
            .map(|n| {
                let t = n as f32 / SAMPLE_RATE as f32;
                let beat = if (t * 4.) as i32 % 2 == 0 { 1. } else { 0.3 };
                let wave: f32 = [330., 880., 2200., 4400.]
                    .iter()
                    .map(|hz| (2. * std::f32::consts::PI * hz * t).sin())
                    .sum();
                (wave * beat * 6000.) as i16
            })
            .collect()
    }

    #[test]
    fn a_signature_has_shazams_header_and_checksum() {
        let signature = Signature::of(&tones(4));
        assert!(!signature.bands.is_empty());
        let binary = signature.to_binary();
        assert_eq!(&binary[0..4], &0xcafe2580u32.to_le_bytes());
        assert_eq!(binary.len() % 4, 0);
        let size = u32::from_le_bytes(binary[8..12].try_into().unwrap()) as usize;
        assert_eq!(size, binary.len() - 48);
        let crc = u32::from_le_bytes(binary[4..8].try_into().unwrap());
        assert_eq!(crc, crc32fast::hash(&binary[8..]));
        assert_eq!(signature.duration_ms(), 4000);
    }

    #[test]
    fn silence_has_no_peaks() {
        assert!(Signature::of(&vec![0; SAMPLE_RATE as usize * 3])
            .bands
            .is_empty());
    }
}
