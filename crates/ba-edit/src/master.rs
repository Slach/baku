//! Offline, stereo-linked mastering. The detector runs ahead of the gain
//! stage, never delaying the presentation. Delivery is gated again after AAC.
use crate::{
    Mastering,
    meter::{self, Meter},
};
use anyhow::{Context, Result, ensure};
use ebur128::{EbuR128, Mode};
use serde::{Deserialize, Serialize};

const MS: usize = 48;
const LOOKAHEAD: usize = 5;

/// AAC is lossy: peaks can grow and integrated level can shift. Pin the
/// actual compensation used for a print so verify and seeking reproduce it.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Calibration {
    margin_db: f32,
    offset_lu: f32,
}

impl Calibration {
    pub fn adjust(&mut self, m: &Meter, settings: &Mastering) -> Result<bool> {
        let excess = m.true_peak_dbtp.map_or(0., |p| p - settings.ceiling());
        let error = match settings.loudness_lufs {
            Some(target) => {
                target
                    - m.lufs
                        .context("AAC has no measurable integrated loudness")?
            }
            None => 0.,
        };
        if excess <= 0. && error.abs() <= 0.2 {
            return Ok(false);
        }
        ensure!(
            settings.limiter(),
            "AAC true peak exceeds {} dBTP; set mastering.true_peak_dbtp to enable limiting",
            settings.ceiling()
        );
        self.margin_db += if excess > 0. {
            excess as f32 + 0.35
        } else {
            0.
        };
        self.offset_lu += error as f32;
        Ok(true)
    }
}

fn ratio(db: f64) -> f64 {
    10f64.powf(db / 20.)
}

// The BS.1770 polyphase FIR runs continuously at 4x. Include its tail,
// including a crest straddling the very last left/right pair.
fn peaks(pcm: &[f32]) -> Result<Vec<f64>> {
    let mut detector = EbuR128::new(2, 48_000, Mode::TRUE_PEAK)?;
    pcm.chunks(2 * MS)
        .chain([&[0.; 2 * MS][..]])
        .map(|slice| {
            detector.add_frames_f32(slice)?;
            Ok(detector.prev_true_peak(0)?.max(detector.prev_true_peak(1)?))
        })
        .collect()
}

/// Each millisecond is bounded at BOTH endpoints; cover the adjacent
/// windows too for FIR group delay. Approach each bound over 5 ms, then
/// recover exponentially (60 ms). Interpolate gain at the sample clock.
fn limit(pcm: &mut [f32], peaks: &[f64], gain: f64, ceiling: f64) -> f64 {
    let mut envelope = vec![1f64; peaks.len()];
    for (i, &peak) in peaks.iter().enumerate() {
        if peak * gain <= ceiling {
            continue;
        }
        let bound = ceiling / (peak * gain);
        for (j, g) in envelope
            .iter_mut()
            .enumerate()
            .take(i + 3)
            .skip(i.saturating_sub(LOOKAHEAD + 1))
        {
            let ramp = i.saturating_sub(j + 1) as f64 / LOOKAHEAD as f64;
            *g = g.min(bound + (1. - bound) * ramp);
        }
    }
    let release = (-1f64 / 60.).exp();
    let mut from = envelope[0];
    let mut min = from;
    for (chunk, &next) in pcm.chunks_mut(2 * MS).zip(&envelope[1..]) {
        let to = next.min(1. - (1. - from) * release);
        min = min.min(to);
        for (i, frame) in chunk.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let g = (gain * (from + (to - from) * i as f64 / MS as f64)) as f32;
            frame[0] *= g;
            frame[1] *= g;
        }
        from = to;
    }
    -20. * min.log10()
}

pub(crate) struct Print {
    pub meter: Meter,
    pub reduction_db: f64,
    pub gain_db: Option<f64>,
}

pub(crate) fn process(
    pcm: &mut [f32],
    settings: &Mastering,
    calibration: Calibration,
) -> Result<Print> {
    if !settings.fx.is_empty() {
        // Mastering is always a continuous offline pass. Pin the processed
        // blocks (as for a limiter) rather than replaying inserts on seek.
        let frames = pcm.as_chunks_mut::<2>().0;
        let mut chain = crate::dsp::Chain::default();
        for start in (0..frames.len()).step_by(crate::sound::BLOCK) {
            let rest = &mut frames[start..];
            let len = rest.len().min(crate::sound::BLOCK);
            let result =
                chain.render(&settings.fx, len, |i| rest.get(i).map(|x| x.map(f64::from)))?;
            for (dst, src) in rest.iter_mut().zip(result) {
                *dst = src.map(|x| x as f32);
            }
        }
    }
    let [num, den] = settings.gain_ratio;
    let master = num as f32 / den as f32;
    if master != 1. {
        pcm.iter_mut().for_each(|s| *s *= master);
    }
    let mut m = meter::measure(pcm)?;
    let trim = 20. * f64::from(master).log10();
    let ceiling = settings.ceiling() - 0.5 - f64::from(calibration.margin_db);
    if !settings.limiter() {
        // Keep the legacy static attenuation and rounding byte-identical.
        let reduction_db = m.true_peak_dbtp.map_or(0., |p| (p - ceiling).max(0.));
        if reduction_db > 0. {
            let gain = ratio(-reduction_db) as f32;
            pcm.iter_mut().for_each(|x| *x *= gain);
            m = meter::measure(pcm)?;
        }
        return Ok(Print {
            meter: m,
            reduction_db,
            gain_db: trim.is_finite().then_some(trim - reduction_db),
        });
    }
    let target = settings
        .loudness_lufs
        .map(|l| l + f64::from(calibration.offset_lu));
    let mut boost = match target {
        Some(l) => {
            l - m
                .lufs
                .context("loudness_lufs needs at least 400 ms and measurable, non-silent audio")?
        }
        None => 0.,
    };
    let input = pcm.to_vec();
    let peaks = peaks(&input)?;
    let mut reduction_db = 0.;
    // Limiting and the relative gate can change integrated loudness.
    // Always start from the original samples, never compound the envelope.
    for iteration in 0..10 {
        pcm.copy_from_slice(&input);
        reduction_db = limit(pcm, &peaks, ratio(boost), ratio(ceiling));
        m = meter::measure(pcm)?;
        let Some(want) = target else { break };
        let error = want - m.lufs.context("limited audio below loudness gate")?;
        if error.abs() <= 0.04 || iteration == 9 {
            break;
        }
        boost += error;
    }
    ensure!(
        m.true_peak_dbtp.is_none_or(|p| p <= settings.ceiling())
            && target.is_none_or(|l| m.lufs.is_some_and(|p| (p - l).abs() <= 0.2)),
        "unreachable loudness/peak combination: measured {:?} LUFS, {:?} dBTP",
        m.lufs,
        m.true_peak_dbtp
    );
    Ok(Print {
        meter: m,
        reduction_db,
        gain_db: trim.is_finite().then_some(trim + boost),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookahead_limits_intersample_crests_without_turning_down_the_whole_film() -> Result<()> {
        let mut pcm: Vec<f32> = (0..96_000)
            .flat_map(|i| {
                let x = (std::f32::consts::TAU * i as f32 / 48.).cos() * 0.06;
                [x, x]
            })
            .collect();
        for at in [48_000, 95_996] {
            for (i, x) in [-0.9, 0.9, 0.9, -0.9].into_iter().enumerate() {
                pcm[2 * (at + i)] = x;
            }
        }
        let settings = Mastering {
            loudness_lufs: Some(-16.),
            true_peak_dbtp: Some(-1.5),
            ..Default::default()
        };
        let print = process(&mut pcm, &settings, Calibration::default())?;
        let m = meter::measure(&pcm)?;
        assert!((m.lufs.unwrap() + 16.).abs() < 0.2 && m.true_peak_dbtp.unwrap() <= -1.5);
        assert!(print.reduction_db > 8. && print.gain_db.unwrap() > 5.);
        // Right channel has no transient. A linked envelope already acts
        // there 2 ms before the left spike; normal level returns later.
        let right = |i: usize| pcm[2 * i + 1];
        assert!(right(47904) < right(24000) * 0.6);
        assert!((right(24000) - right(81600)).abs() < 0.001);
        Ok(())
    }

    #[test]
    fn gated_silence_does_not_claim_a_target() {
        let mut silence = vec![0.; 96_000];
        let settings = Mastering {
            loudness_lufs: Some(-16.),
            ..Default::default()
        };
        assert!(process(&mut silence, &settings, Calibration::default()).is_err());
    }
}
