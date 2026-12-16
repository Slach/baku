//! Random splits include reads wholly inside an STFT hop's pending output.
use ba_edit::mix::{self, MixState, Stem};
use serde_json::json;
use std::collections::BTreeMap;
use tear_pbt::prelude::*;

#[tear_pbt::test(profile = "pr")]
fn checkpoint_restores_sample_clock() {
    property(
        r#gen::tuple((
            r#gen::i32_range(1..=4999),
            r#gen::i32_range(20..=20000),
            r#gen::i32_range(-500..=500),
        )),
        |_, (split, hz, at)| {
            let stem: Stem = serde_json::from_value(json!({"id":"vo","at":at,"samples":5600,"fx":[
                {"kind":"highpass","hz":hz,"order":4},
                {"kind":"denoise","strength":0.7},
                {"kind":"compressor","threshold_db":-24,"ratio":3,"attack_ms":2,"release_ms":80}
            ]}))
            .unwrap();
            // Exercise warm spectral histories as well as dry tonal starts.
            let mut seed = 42u32;
            let media = BTreeMap::from([(
                "vo".to_string(),
                (0..11200)
                    .map(|i| {
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        if i < 4000 && split % 2 == 0 {
                            seed as i32 as f32 * 1e-11
                        } else {
                            (i as f32 * 0.123).sin() * 0.2
                        }
                    })
                    .collect(),
            )]);
            let render = |start: usize, len: usize, s: &mut MixState| {
                mix::mix_block(std::slice::from_ref(&stem), &media, start as u64, len, s)
                    .unwrap()
                    .pcm
            };
            let whole = render(0, 5100, &mut MixState::default());
            let mut state = MixState::default();
            let n = split as usize;
            let mut split = render(0, n, &mut state);
            for (start, len) in [(n, 1), (n + 1, 5099 - n)] {
                state = serde_json::from_slice(&serde_json::to_vec(&state).unwrap()).unwrap();
                split.extend(render(start, len, &mut state));
            }
            assert!(
                whole
                    .iter()
                    .zip(&split)
                    .all(|(a, b)| a.is_finite() && a.to_bits() == b.to_bits())
            );
            assert_eq!(split.len(), whole.len());
        },
    )
    .property_id("P-EDIT-DSP-1")
    .title("DSP resume across arbitrary clock and hop boundaries")
    .suppress_health_check(HealthCheck::TooSlow)
    .runs(24)
    .check();
}
