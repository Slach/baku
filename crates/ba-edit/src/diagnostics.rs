//! Advisory WAV inspection. Average channel powers, never the waveforms:
//! an anti-phase stereo tone must not disappear from the spectrum.
use rustfft::{Fft, FftDirection, algorithm::Radix4, num_complex::Complex64};
use serde_json::{Value, json};
use std::f64::consts::TAU;

const FFT: usize = 32768;
const WINDOW: usize = FFT / 2;
const HOP: usize = WINDOW / 2;
const HZ: f64 = 48000. / FFT as f64;

fn db(power: f64) -> Option<f64> {
    (power > 0.).then(|| 10. * power.log10())
}

// Hann, 50% overlap, 2x zero padding. Include partial windows centred
// outside the recording, normalizing by the actual sum of window squares.
fn welch(pcm: &[f32], channels: usize) -> Vec<f64> {
    let frames = pcm.len() / 2;
    let fft = Radix4::new(FFT, FftDirection::Forward);
    let mut data = vec![Complex64::default(); FFT];
    let mut scratch = vec![Complex64::default(); fft.get_inplace_scratch_len()];
    let window: Vec<_> = (0..WINDOW)
        .map(|i| 0.5 - 0.5 * (TAU * i as f64 / WINDOW as f64).cos())
        .collect();
    let mut power = vec![0.; FFT / 2 + 1];
    let mut norm = 0.;
    for center in (0..frames + HOP).step_by(HOP) {
        for c in 0..channels {
            data.fill(Complex64::default());
            for i in center.saturating_sub(HOP)..frames.min(center + HOP) {
                let k = i + HOP - center;
                data[k].re = f64::from(pcm[i * 2 + c]) * window[k];
                norm += window[k] * window[k];
            }
            fft.process_with_scratch(&mut data, &mut scratch);
            for (p, x) in power.iter_mut().zip(&data) {
                *p += x.norm_sqr();
            }
        }
    }
    power[0] *= 0.5;
    power[FFT / 2] *= 0.5;
    for p in &mut power {
        *p *= 2. / (norm * FFT as f64);
    }
    power
}

fn peaks(power: &[f64]) -> Vec<Value> {
    let mut peaks = vec![];
    for k in 2..power.len() - 1 {
        let hz = k as f64 * HZ;
        if !(28.0..=1002.).contains(&hz) || power[k] <= power[k - 1] || power[k] < power[k + 1] {
            continue;
        }
        // Relative to the local median, excluding the main lobe.
        let mut side: Vec<_> = (k.saturating_sub(24)..=k + 24)
            .filter(|j| j.abs_diff(k) > 5)
            .map(|j| power[j])
            .collect();
        side.sort_unstable_by(f64::total_cmp);
        let prominence = 10. * (power[k] / side[side.len() / 2].max(1e-24)).log10();
        let level = 10. * power[k - 3..=k + 3].iter().sum::<f64>().log10();
        if prominence < 8. || level < -80. {
            continue;
        }
        let [a, b, c] = [k - 1, k, k + 1].map(|i| power[i].max(1e-30).ln());
        let hz = hz + HZ * 0.5 * (a - c) / (a - 2. * b + c);
        if (30.0..=1000.).contains(&hz) {
            peaks.push((level, hz, prominence));
        }
    }
    peaks.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut selected = Vec::<f64>::new();
    peaks
        .into_iter()
        .filter_map(|(level, hz, prominence)| {
            if selected.iter().any(|&f| (f - hz).abs() < 8.) {
                return None;
            }
            selected.push(hz);
            Some(json!({"hz":hz,"level_dbfs":level,"prominence_db":prominence}))
        })
        .take(5)
        .collect()
}

pub(crate) fn inspect(pcm: &[f32], channels: usize) -> Value {
    let mut clipped_samples = 0u64;
    let mut clipped_runs = 0u64;
    let mut dc = 0f64;
    for c in 0..channels {
        let mut sum = 0.;
        let mut run = false;
        for &x in pcm.iter().skip(c).step_by(2) {
            sum += f64::from(x);
            let hot = x.abs() >= 0.999;
            clipped_samples += u64::from(hot);
            clipped_runs += u64::from(hot && !run);
            run = hot;
        }
        let mean = sum / (pcm.len() / 2) as f64;
        if mean.abs() > dc.abs() {
            dc = mean;
        }
    }
    let mut levels: Vec<_> = pcm
        .chunks(4800)
        .map(|chunk| chunk.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / chunk.len() as f64)
        .collect();
    levels.sort_unstable_by(f64::total_cmp);
    let percentile = |p: usize| db(levels[(levels.len() * p).div_ceil(100) - 1]);
    let floor = percentile(10);
    let snr = percentile(90).zip(floor).map(|(high, low)| high - low);
    let power = welch(pcm, channels);
    let mut bands = [0.; 6];
    for (k, p) in power.iter().enumerate() {
        let hz = k as f64 * HZ;
        let band = [40., 160., 300., 3000., 8000.].partition_point(|&edge| edge <= hz);
        bands[band] += p;
    }
    let hum = peaks(&power);
    let mut warnings = vec![];
    if clipped_samples > 0 {
        warnings.push("hard_clipping");
    }
    if dc.abs() > 0.01 {
        warnings.push("dc_offset");
    }
    if bands[1] > bands[3] && bands[1] > 1e-6 {
        warnings.push("low_end_boom_over_speech");
    }
    if !hum.is_empty() {
        warnings.push("tonal_hum_spike");
    }
    if floor.is_some_and(|v| v > -40.) {
        warnings.push("high_noise_floor");
    }
    json!({"clipped_samples":clipped_samples,"clipped_runs":clipped_runs,"dc_offset":dc,
        "noise_floor_p10_dbfs":floor,"estimated_snr_db":snr,
        "bands_dbfs":{"sub_lt_40hz":db(bands[0]),"low_40_160hz":db(bands[1]),"low_mid_160_300hz":db(bands[2]),"speech_300_3000hz":db(bands[3]),"presence_3_8khz":db(bands[4]),"air_gt_8khz":db(bands[5])},
        "hum_peaks":hum,"warnings":warnings})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opposite_phase_hum_has_calibrated_power() {
        let pcm: Vec<_> = (0..96000)
            .flat_map(|i| {
                let t = i as f64 / 48000.;
                let x = (0.2 * (TAU * 60. * t).sin() + 0.1 * (TAU * 600. * t).sin()) as f32;
                [x, -x]
            })
            .collect();
        let report = inspect(&pcm, 2);
        for (key, expected) in [("low_40_160hz", -16.99), ("speech_300_3000hz", -23.01)] {
            assert!((report["bands_dbfs"][key].as_f64().unwrap() - expected).abs() < 0.1);
        }
        for (i, hz) in [60., 600.].into_iter().enumerate() {
            assert!((report["hum_peaks"][i]["hz"].as_f64().unwrap() - hz).abs() < 0.1);
        }
        assert!(
            report["warnings"]
                .as_array()
                .unwrap()
                .contains(&json!("tonal_hum_spike"))
        );
    }

    #[test]
    fn clips_count_source_channels_and_silent_windows_are_null() {
        let mut pcm = vec![0.; 96000];
        for i in [0, 1, 2, 50] {
            pcm[i] = -0.999;
        }
        let stereo = inspect(&pcm, 2);
        assert_eq!(stereo["clipped_samples"], 4);
        assert_eq!(stereo["clipped_runs"], 3);
        assert!(stereo["noise_floor_p10_dbfs"].is_null());
        assert!(stereo["estimated_snr_db"].is_null());
        let mono = inspect(&[1., 1., 1., 1., 0., 0.], 1);
        assert_eq!(mono["clipped_samples"], 2);
        assert_eq!(mono["clipped_runs"], 1);
        assert!((mono["dc_offset"].as_f64().unwrap() - 2. / 3.).abs() < 1e-10);
        assert_eq!(inspect(&[0.; 2], 1)["warnings"], json!([]));
    }
}
