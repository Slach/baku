use super::*;
use crate::mix::{MixState, Stem, mix_block};
use Fx::*;
use rustfft::{Fft, FftDirection, algorithm::Radix4, num_complex::Complex64};
use std::collections::BTreeMap;

fn render(fx: &[Fx], len: usize, signal: impl Fn(usize) -> f64) -> Vec<f64> {
    Chain::default()
        .render(fx, len, |i| (i < len).then(|| [signal(i); 2]))
        .unwrap()
        .into_iter()
        .map(|x| x[0])
        .collect()
}

#[test]
fn impulse_fft_matches_prewarped_analog_responses() {
    const N: usize = 65536;
    let fft = Radix4::new(N, FftDirection::Forward);
    let hz = 1500.;
    let q = 1.25;
    let gain_db = 9.;
    for effect in [
        Highpass {
            hz,
            order: 2,
            q: None,
        },
        Highpass {
            hz,
            order: 4,
            q: None,
        },
        Lowpass {
            hz,
            order: 2,
            q: None,
        },
        Lowpass {
            hz,
            order: 4,
            q: None,
        },
        Bandpass { hz, q },
        Notch {
            hz,
            q,
            harmonics: 1,
        },
        Peaking { hz, q, gain_db },
        LowShelf { hz, q, gain_db },
        HighShelf { hz, q, gain_db },
    ] {
        let mut data: Vec<_> = render(&[effect], N, |i| if i == 0 { 1. } else { 0. })
            .into_iter()
            .map(Complex64::from)
            .collect();
        fft.process(&mut data);
        for (k, v) in data.iter().enumerate().take(27307).skip(28) {
            let x = (std::f64::consts::PI * k as f64 / N as f64).tan()
                / (std::f64::consts::PI / 32.).tan();
            let g = linear(f64::from(gain_db) / 2.);
            let d = x / f64::from(q);
            let den = (1. - x * x).hypot(d);
            let low = (g - x * x).hypot(g.sqrt() * d);
            let high = (1. - g * x * x).hypot(g.sqrt() * d);
            let expected = match effect {
                Highpass { order, .. } => 1. / (1. + x.powi(-2 * i32::from(order))).sqrt(),
                Lowpass { order, .. } => 1. / (1. + x.powi(2 * i32::from(order))).sqrt(),
                Bandpass { .. } => d / den,
                Notch { .. } => (1. - x * x).abs() / den,
                Peaking { .. } => (1. - x * x).hypot(d * g) / (1. - x * x).hypot(d / g),
                LowShelf { .. } => g * low / high,
                HighShelf { .. } => g * high / low,
                _ => unreachable!(),
            };
            if expected < 1e-12 {
                assert!(v.norm() < linear(-30.));
            } else {
                assert!(
                    (20. * (v.norm() / expected).log10()).abs() < 0.15,
                    "{effect:?} bin {k}"
                );
            }
        }
    }
}

#[test]
fn extreme_dc_impulse_and_silence_are_stable() {
    for hz in [20., 20000.] {
        let q = 100.;
        let gain_db = 24.;
        for fx in [
            Lowpass {
                hz,
                order: 4,
                q: None,
            },
            Highpass {
                hz,
                order: 4,
                q: None,
            },
            Bandpass { hz, q },
            Notch {
                hz,
                q,
                harmonics: 1,
            },
            Peaking { hz, q, gain_db },
            LowShelf { hz, q, gain_db },
            HighShelf { hz, q, gain_db },
        ] {
            let y = render(&[fx], 96000, |i| match i {
                0 => -1.,
                1..24000 => 1.,
                _ => 0.,
            });
            assert!(
                y.iter()
                    .all(|v| v.is_finite() && !v.is_subnormal() && v.abs() < 100.)
            );
        }
    }
    let y = render(
        &[Notch {
            hz: 60.,
            q: 8.,
            harmonics: 6,
        }],
        96000,
        |i| (1..=6).map(|n| sine(i, 60. * n as f64)).sum(),
    );
    assert!(y[72000..].iter().all(|v| v.abs() < 0.001));
}

fn compressor() -> Fx {
    Compressor {
        threshold_db: -20.,
        ratio: 4.,
        knee_db: 8.,
        attack_ms: 10.,
        release_ms: 50.,
        makeup_db: 0.,
        detector: Detector::Peak,
    }
}
#[test]
fn linked_log_compression_knee_and_time_constants() {
    for (db, loss) in [(-30., 0.), (-24., 0.), (-20., 0.75), (-16., 3.), (-4., 12.)] {
        let x = linear(db);
        let y = Chain::default()
            .render(&[compressor()], 12000, |_| Some([x, x / 4.]))
            .unwrap();
        assert!((20. * (x / y[11999][0]).log10() - loss).abs() < 1e-6);
        assert_eq!(y[11999][0], 4. * y[11999][1]);
    }
    let y = render(
        &[compressor()],
        24000,
        |i| if i < 12000 { 1. } else { 0.01 },
    );
    assert!(y[..12000].windows(2).all(|p| p[0] > p[1]));
    assert!((-20. * y[479].log10() - 15. * (1. - (-1f64).exp())).abs() < 1e-6);
    assert!(y[13000..].windows(2).all(|p| p[0] < p[1]));
    // After the short peak follower and attack transients have settled,
    // the remaining reduction decays by 1/e every 50 ms (2400 samples).
    let loss = |i: usize| -20. * (y[i] / 0.01).log10();
    assert!((loss(20400) / loss(18000) - (-1f64).exp()).abs() < 0.001);
}

fn gate() -> Fx {
    Gate {
        threshold_db: -30.,
        ratio: 4.,
        floor_db: -40.,
        attack_ms: 2.,
        hold_ms: 10.,
        release_ms: 10.,
        hysteresis_db: 6.,
    }
}
#[test]
fn gate_holds_through_threshold_noise_and_closes() {
    let x = |i| {
        linear(match i {
            0..4000 => -26.,
            4000..16000 => -32. + 2.5 * sine(i, 15.),
            _ => -55.,
        })
    };
    let y = render(&[gate()], 32000, x);
    for (i, sample) in y.iter().enumerate().take(16000).skip(4000) {
        assert!((sample / x(i) - 1.).abs() < 1e-6);
    }
    assert!(y[31999] / x(31999) < 0.011);
}

fn sine(i: usize, hz: f64) -> f64 {
    (i as f64 * TAU * hz / RATE).sin()
}
fn deesser() -> Fx {
    Deesser {
        hz: 7000.,
        q: 2.,
        threshold_db: -25.,
        ratio: 6.,
        max_reduction_db: 12.,
        attack_ms: 1.,
        release_ms: 30.,
    }
}
#[test]
fn split_band_deesser_and_soft_ceiling() {
    let x = |i| {
        0.3 * sine(i, 400.)
            + if (12000..36000).contains(&i) {
                0.4 * sine(i, 7000.)
            } else {
                0.
            }
    };
    let y = render(&[deesser()], 48000, x);
    let gain = |hz| {
        let project =
            |f: &dyn Fn(usize) -> f64| (24000..36000).map(|i| f(i) * sine(i, hz)).sum::<f64>();
        20. * (project(&|i| y[i]) / project(&x)).abs().log10()
    };
    assert!(gain(7000.) < -9. && gain(400.).abs() < 0.2);
    let y = render(
        &[SoftClip {
            drive_db: 12.,
            ceiling_db: -3.,
        }],
        48000,
        |i| sine(i, 1000.),
    );
    assert!(y.iter().all(|v| v.abs() <= linear(-3.)));
    assert!(y[1] < y[2] && y[2] < y[3]);
}

fn denoise() -> Fx {
    Denoise {
        mode: Mode::Spectral,
        strength: 1.,
        floor_db: -24.,
    }
}

#[test]
fn stationary_noise_reduction_preserves_voiced_harmonics() {
    let n = 144000;
    let speech = |i: usize| {
        let t = i as f64 / RATE;
        if t < 0.32 {
            return 0.;
        }
        (TAU * t * 2.).sin().abs()
            * (1..=12)
                .map(|j| {
                    (TAU * (150. * t + 0.35 * (TAU * 1.2 * t).sin()) * j as f64).sin() * 0.16
                        / j as f64
                })
                .sum::<f64>()
    };
    // Voss-McCartney pink noise plus independent white and mains hum.
    let mut seed = 42u32;
    let mut random = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        f64::from(seed as i32) / 2147483648.
    };
    let mut rows = [0.; 12];
    let noisy: Vec<_> = (0..n)
        .map(|i: usize| {
            let row = (i + 1).trailing_zeros() as usize;
            if row < rows.len() {
                rows[row] = random();
            }
            speech(i) + 0.05 * random() + 0.007 * rows.iter().sum::<f64>() + 0.018 * sine(i, 60.)
        })
        .collect();
    let y = render(&[denoise()], n, |i| noisy[i]);
    let error = |x: &[f64]| {
        x.iter()
            .enumerate()
            .map(|(i, v)| (v - speech(i)).powi(2))
            .sum::<f64>()
    };
    let improvement = 10. * (error(&noisy) / error(&y)).log10();
    assert!(improvement >= 10., "{improvement} dB");
    let reference: Vec<_> = (0..n).map(speech).collect();
    let projection = reference.iter().zip(&y).map(|(x, y)| x * y).sum::<f64>()
        / reference.iter().map(|x| x * x).sum::<f64>();
    assert!((0.95..1.05).contains(&projection));
}

#[test]
fn all_inserts_are_bit_exact_across_six_disk_checkpoints() {
    let n = 144000;
    let stems = [Stem {
        id: "fx".into(),
        samples: n,
        fx: vec![
            Highpass {
                hz: 20.,
                order: 4,
                q: None,
            },
            Lowpass {
                hz: 20000.,
                order: 2,
                q: None,
            },
            Bandpass { hz: 1200., q: 0.3 },
            Notch {
                hz: 50.,
                q: 15.,
                harmonics: 6,
            },
            Peaking {
                hz: 500.,
                q: 1.,
                gain_db: 2.,
            },
            LowShelf {
                hz: 80.,
                q: 0.7,
                gain_db: -2.,
            },
            HighShelf {
                hz: 7000.,
                q: 0.7,
                gain_db: 3.,
            },
            denoise(),
            gate(),
            compressor(),
            deesser(),
            SoftClip {
                drive_db: 2.,
                ceiling_db: -1.,
            },
        ],
        ..Default::default()
    }];
    let media = BTreeMap::from([(
        "fx".into(),
        (0..2 * n)
            .map(|i| (0.6 * sine(i as usize, 437.) + 0.2 * sine(i as usize, 3499.)) as f32)
            .collect(),
    )]);
    let mut full = MixState::default();
    let one = mix_block(&stems, &media, 0, n as usize, &mut full)
        .unwrap()
        .pcm;
    assert!(one.iter().any(|v| v.abs() > 0.001));
    let mut state = MixState::default();
    for i in 0..6 {
        let split = mix_block(&stems, &media, i * 24000, 24000, &mut state).unwrap();
        for (j, v) in split.pcm.iter().enumerate() {
            assert_eq!(v.to_bits(), one[i as usize * 48000 + j].to_bits());
        }
        state = serde_json::from_slice(&serde_json::to_vec(&state).unwrap()).unwrap();
    }
    assert_eq!(state, full);
}

#[test]
fn strict_insert_validation() {
    for bad in [
        Highpass {
            hz: 20.,
            order: 3,
            q: None,
        },
        Lowpass {
            hz: 24000.,
            order: 2,
            q: None,
        },
        Bandpass {
            hz: 50.,
            q: f32::NAN,
        },
        Notch {
            hz: 4000.,
            harmonics: 6,
            q: 1.,
        },
        SoftClip {
            drive_db: f32::INFINITY,
            ceiling_db: 0.,
        },
    ] {
        assert!(validate(&[bad]).is_err());
    }
    assert!(validate(&[denoise(), denoise()]).is_err());
    assert!(serde_json::from_str::<Fx>(r#"{"kind":"gate","hz":50}"#).is_err());
    assert!(serde_json::from_str::<Fx>(r#"{"kind":"lowpass","hz":50,"typo":1}"#).is_err());
}

#[test]
fn review_compressor_does_not_latch_a_click() {
    let c = Compressor {
        threshold_db: -20.,
        ratio: 4.,
        knee_db: 0.,
        attack_ms: 50.,
        release_ms: 500.,
        makeup_db: 0.,
        detector: Detector::Peak,
    };
    let y = render(&[c], 12000, |i| if i < 48 { 0.398 } else { 0.0891 });
    let loss = |i: usize| -20. * (y[i] / 0.0891).log10();
    assert!(loss(6143) < 1.2, "{} dB after click", loss(6143));
    assert!((800..11999).all(|i| loss(i) >= loss(i + 1)));
}

#[test]
fn review_deesser_releases_after_sibilant_tick() {
    let fx = Deesser {
        hz: 7000.,
        q: 2.,
        threshold_db: -20.,
        ratio: 6.,
        max_reduction_db: 18.,
        attack_ms: 50.,
        release_ms: 500.,
    };
    let mut chain = Chain::default();
    let mut losses = vec![];
    for block in 0..15 {
        chain
            .render(&[fx], 480, |i| {
                let t = block * 480 + i;
                Some([sine(t, 7000.) * if t < 48 { 1. } else { 0.01 }; 2])
            })
            .unwrap();
        losses.push(f64::from_bits(chain.stages[0].reduction));
    }
    assert!(losses[2..].windows(2).all(|p| p[0] >= p[1]), "{losses:?}");
}

#[test]
fn review_gate_is_closed_from_first_sample_and_on_reentry() {
    let fx = Gate {
        threshold_db: -30.,
        ratio: 4.,
        floor_db: -40.,
        attack_ms: 2.,
        hold_ms: 10.,
        release_ms: 200.,
        hysteresis_db: 6.,
    };
    let stems = [Stem {
        id: "room".into(),
        samples: 1000,
        fx: vec![fx],
        ..Default::default()
    }];
    let media = BTreeMap::from([("room".into(), vec![0.0056234; 2000])]);
    let mut state = MixState::default();
    for _ in 0..2 {
        let y = mix_block(&stems, &media, 0, 1000, &mut state).unwrap();
        assert!(
            y.pcm.iter().all(|x| (*x - 0.000056234).abs() < 1e-10),
            "{}",
            y.pcm[0]
        );
        mix_block(&stems, &media, 1000, 1, &mut state).unwrap();
    }
}

#[test]
fn review_fourth_order_rejects_duplicate_resonance() {
    for kind in ["highpass", "lowpass"] {
        let fx: Fx =
            serde_json::from_value(serde_json::json!({"kind":kind,"order":4,"hz":1000,"q":100}))
                .unwrap();
        assert!(validate(&[fx]).is_err());
    }
}

#[test]
fn review_post_fader_overflow_is_rejected() {
    let stem = Stem {
        id: "loud".into(),
        samples: 1,
        gain_ratio: [64, 1],
        gain_db: 36.,
        fx: vec![Peaking {
            hz: 1000.,
            q: 1.,
            gain_db: 0.,
        }],
        ..Default::default()
    };
    let media = BTreeMap::from([("loud".into(), vec![f32::MAX / 4.; 2])]);
    assert!(mix_block(&[stem], &media, 0, 1, &mut MixState::default()).is_err());
}

#[test]
fn review_digital_lead_in_does_not_disable_noise_tracking() {
    let mut seed = 123u32;
    let noise: Vec<_> = (0..72000)
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            f64::from(seed as i32) / 214748364800.
        })
        .collect();
    for lead in [24000, 512, 2048] {
        let y = render(&[denoise()], lead + noise.len(), |i| {
            if i < lead { 0. } else { noise[i - lead] }
        });
        let energy = |x: &[f64]| x[24000..].iter().map(|v| v * v).sum::<f64>();
        let attenuation = 10. * (energy(&noise) / energy(&y[lead..])).log10();
        assert!(attenuation > 10., "lead {lead}: {attenuation} dB");
        let mut chain = Chain::default();
        for (block, expected) in y.chunks(24000).enumerate() {
            let split = chain
                .render(&[denoise()], expected.len(), |i| {
                    let t = block * 24000 + i;
                    if t < lead {
                        Some([0.; 2])
                    } else {
                        noise.get(t - lead).map(|&v| [v; 2])
                    }
                })
                .unwrap();
            assert!(
                split
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| a[0].to_bits() == b.to_bits())
            );
            chain = serde_json::from_slice(&serde_json::to_vec(&chain).unwrap()).unwrap();
        }
    }
}

#[test]
fn review_silent_history_preserves_isolated_impact() {
    for first in [0., 2f64.powi(-23)] {
        let y = render(&[denoise()], 2049, |i| match i {
            0 => first,
            2048 => 0.5,
            _ => 0.,
        });
        assert!((y[2048] - 0.5).abs() < 0.005, "{first}: {}", y[2048]);
    }
}

fn voiced_gain(lead: usize, duration: usize, voice: impl Fn(usize) -> f64) -> f64 {
    let y = render(&[denoise()], lead + duration, |i| {
        if i < lead { 0. } else { voice(i - lead) }
    });
    let input = (0..duration).map(|i| voice(i).powi(2)).sum::<f64>();
    10. * (y[lead..].iter().map(|x| x * x).sum::<f64>() / input).log10()
}

#[test]
fn review_voice_after_digital_silence_keeps_attack() {
    let gain = voiced_gain(9728, 512, |i| 0.5 * sine(i, 1968.75));
    assert!(gain.abs() < 0.25, "{gain} dB");
}

#[test]
fn review_cold_start_does_not_learn_sustained_vowel() {
    let gain = voiced_gain(0, 144000, |i| 0.5 * sine(i, 1968.75));
    assert!(gain.abs() < 0.25, "{gain} dB");
}

#[test]
fn review_trimmed_syllable_keeps_first_120_ms() {
    let gain = voiced_gain(0, 5760, |i| {
        (1..=12)
            .map(|k| 0.16 * sine(i, 150. * k as f64) / k as f64)
            .sum::<f64>()
            * (TAU * 2. * i as f64 / RATE).cos()
    });
    assert!(gain.abs() < 1., "{gain} dB");
}
