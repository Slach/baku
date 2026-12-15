//! Measurements at the edges of a finite presentation and a moving source.
use anyhow::Result;
use ba_edit::{
    meter,
    mix::{self, Doppler, Duck, MixState, Role, Stem},
};
use std::collections::BTreeMap;

#[test]
fn true_peak_includes_the_last_intersample_crest() -> Result<()> {
    let mut pcm = vec![0.0; 48000 * 2];
    for (pair, sample) in pcm[47996 * 2..]
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip([-0.8, 0.8, 0.8, -0.8])
    {
        pair.fill(sample);
    }
    let m = meter::measure(&pcm)?;
    pcm.extend([0.; 64]);
    let padded = meter::measure(&pcm)?;
    assert_eq!(m.frames, 48_000);
    assert_eq!(m.peak_sample, 47_996);
    assert!(m.true_peak_dbtp.unwrap() > 2.0, "lost end crest: {m:?}");
    assert_eq!(m.true_peak_dbtp, padded.true_peak_dbtp);
    Ok(())
}

#[test]
fn doppler_dialogue_keys_the_bed_at_arrival_time() -> Result<()> {
    let voice = Stem {
        id: "voice".into(),
        samples: 48000,
        doppler: Some(Doppler {
            apex: 24000,
            speed: 34.3,
            closest: 1.,
            sound_speed: 343.,
        }),
        ..Default::default()
    };
    let bed = Stem {
        id: "bed".into(),
        role: Role::Music,
        samples: 48000,
        duck: Some(Duck {
            key: voice.id.clone(),
            attack: 0,
            release: 0,
            threshold_db: -30.,
            depth_db: 6.,
            ..Default::default()
        }),
        ..Default::default()
    };
    let source = (0..48000)
        .flat_map(|i| [if (6000..6480).contains(&i) { 0.5 } else { 0.0 }, 0.])
        .collect();
    let media = BTreeMap::from([
        (voice.id.clone(), source),
        (bed.id.clone(), [0.0, 0.5].repeat(48000)),
    ]);
    let block = mix::mix_block(&[voice, bed], &media, 0, 48000, &mut MixState::default())?;
    assert_eq!(block.pcm[2 * 6100], 0.);
    assert!(block.pcm[2 * 7800] > 0.49);
    let down = 0.5 * 10f32.powf(-6. / 20.);
    for (i, &[spoken, music]) in block.pcm.as_chunks::<2>().0.iter().enumerate() {
        let expected = if spoken > 10f32.powf(-30. / 20.) {
            down
        } else {
            0.5
        };
        assert!(
            (music - expected).abs() < 1e-6,
            "misaligned at sample {i}: voice {spoken}, bed {music}"
        );
    }
    Ok(())
}

#[test]
fn short_equal_length_signals_test_competing_signed_lags() -> Result<()> {
    let pulse = |center: f32| -> Vec<f32> {
        (0..2000)
            .flat_map(|i| [0.1 * (-((i as f32 - center) / 45.).powi(2)).exp(); 2])
            .collect()
    };
    for delay in [4, -4, 0] {
        let result = meter::alignment(&pulse(973.), &pulse(973. + delay as f32))?;
        assert_eq!(result[0].lag_samples, Some(delay), "{result:?}");
    }
    Ok(())
}

#[test]
fn cue_trim_fades_and_dropouts_are_sample_exact() -> Result<()> {
    let mut cue: Stem = serde_json::from_value(serde_json::json!({
        "id":"bed","source":"bed.wav","sha256":"0".repeat(64),"role":"music",
        "at":100,"source_in":18,"samples":2400,"gain_db":-6,
        "fade_in_ms":12,"fade_out_ms":12,
        "duck_ranges":[{"at":[800,1100],"duck_db":-18}],
        "silence":[[999,1050]]
    }))?;
    let mut wav = vec![1.; 2 * 2418];
    wav[..36].fill(0.);
    let media = BTreeMap::from([("bed".into(), wav)]);
    let render = |s: &Stem| -> Result<_> {
        let stems = std::slice::from_ref(s);
        mix::validate(stems)?;
        mix::mix_block(stems, &media, 0, 2501, &mut MixState::default())
    };
    let linear = render(&cue)?;
    let trim = 10f32.powf(-6. / 20.);
    let level = |i: usize| linear.pcm[2 * i] / trim;
    assert_eq!((level(99), level(100), level(676)), (0., 0., 1.));
    assert!((level(388) - 0.5).abs() < 1e-6);
    assert!((level(800) - 10f32.powf(-18. / 20.)).abs() < 1e-6);
    assert!(level(998) > 0. && (999..1050).all(|i| level(i) == 0.) && level(1050) > 0.);
    assert_eq!(
        (level(1100), level(1924), level(2499), level(2500)),
        (1., 1., 0., 0.)
    );
    assert!((level(1925) - 574. / 575.).abs() < 1e-6);
    cue.fade_curve = mix::Fade::Exponential;
    let exponential = render(&cue)?;
    assert!(exponential.pcm[776] > 0. && exponential.pcm[776] < linear.pcm[776]);
    cue.fade_out = 12;
    assert!(render(&cue).is_err());
    Ok(())
}

#[test]
fn dialogue_hold_and_headroom_cross_cache_boundaries() -> Result<()> {
    let mut stems: Vec<Stem> = serde_json::from_value(serde_json::json!([
        {"id":"key","role":"dialogue","source":"a.wav","sha256":"0".repeat(64),"at":23900,"samples":100},
        {"id":"bed","role":"music","source":"b.wav","sha256":"1".repeat(64),"samples":26000,
         "duck":{"duck_db":-18,"hold_ms":12,"attack_ms":0,"release_ms":0}},
        {"id":"fx","role":"sfx","source":"a.wav","sha256":"0".repeat(64),"at":25000,"samples":100}
    ]))?;
    mix::validate(&stems)?;
    let media = BTreeMap::from([
        ("key".into(), [0., 0.2].repeat(100)),
        ("fx".into(), [0., 0.7].repeat(100)),
        ("bed".into(), [1., 0.].repeat(26_000)),
    ]);
    let mut st = MixState::default();
    let a = mix::mix_block(&stems, &media, 0, 24000, &mut st)?;
    let b = mix::mix_block(&stems, &media, 24000, 2000, &mut st)?;
    assert_eq!((a.duck_events, b.duck_events), (1, 0));
    let down = 10f32.powf(-18. / 20.);
    assert!((0..576).all(|i| (b.pcm[2 * i] - down).abs() < 1e-6));
    assert_eq!((b.pcm[1152], b.pcm[2000], b.pcm[2001]), (1., 1., 0.7));
    stems[1].duck.as_mut().unwrap().headroom_db = Some(12.);
    let all = mix::mix_block(&stems, &media, 0, 26000, &mut MixState::default())?;
    assert!((all.pcm[48000] - 0.2 * 10f32.powf(-12. / 20.)).abs() < 1e-6);
    Ok(())
}
