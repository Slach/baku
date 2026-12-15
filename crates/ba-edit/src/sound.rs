//! Sound has its own dependency clock: fixed 500 ms PCM blocks with exact
//! envelope checkpoints; one continuous, reusable AAC print after mastering.
use crate::{
    Project, Timeline,
    cache::{self, Payload},
    codec::{self, Packets},
    master::{self, Calibration},
    meter::Meter,
    mix::{self, MixState, Stem},
};
use anyhow::{Context, Result, bail, ensure};
use ba_frames::{file_hash, key, sha256};
use hound::{SampleFormat, WavReader};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Cursor,
};

pub(crate) const BLOCK: usize = 24_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SoundProof {
    pub mastering: crate::Mastering,
    pub samples: u64,
    pub meter: Meter,
    pub max_duck_db: f32,
    pub reduction_db: f64,
    #[serde(default)]
    pub master_gain_db: Option<f64>,
    #[serde(default)]
    pub duck_events: u64,
    #[serde(default)]
    pub(crate) calibration: Calibration,
    pub blocks: Vec<String>,
    pub pcm_keys: Vec<String>,
    pub aac: String,
}

pub(crate) struct Sound {
    pub proof: SoundProof,
    pub pcm: Vec<f32>,
    pub audio: Packets,
    pub remixed: Vec<[u64; 2]>,
    pub encoded: bool,
}

type Checkpoint = BTreeMap<String, u64>;
fn checkpoint(state: &MixState) -> Checkpoint {
    state
        .duck
        .iter()
        .map(|(id, v)| (id.clone(), v.to_bits()))
        .collect()
}

#[derive(Default, Serialize, Deserialize)]
struct Envelope {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    fx: BTreeMap<String, crate::dsp::Chain>,
    detectors: BTreeMap<String, mix::Detector>,
    events: u64,
}

// The original two-element header remains readable and unchanged for
// blocks with no detector history or range starts.
#[derive(Deserialize)]
struct Header(u32, Checkpoint, #[serde(default)] Option<Envelope>);

#[derive(Default)]
struct Block {
    samples: Vec<f32>,
    duck: f32,
    state: Checkpoint,
    envelope: Option<Envelope>,
}

impl Block {
    // Auxiliary event/hold history affects the cache key of the *next*
    // block, not the audio print. Keep the original PCM digest for old
    // proofs, playback and AAC keys even after adding this metadata.
    fn print_digest(&self, digest: String) -> Result<String> {
        if self.envelope.is_none() {
            return Ok(digest);
        }
        Ok(sha256(&self.payload(None)?))
    }

    fn payload(&self, envelope: Option<&Envelope>) -> Result<Vec<u8>> {
        let mut data = Vec::with_capacity(self.samples.len() * 4 + 128);
        let depth = self.duck.to_bits();
        let header = match envelope {
            Some(e) => serde_json::to_vec(&(depth, &self.state, e))?,
            None => serde_json::to_vec(&(depth, &self.state))?,
        };
        cache::append(&mut data, &header)?;
        for s in &self.samples {
            data.extend(s.to_le_bytes());
        }
        Ok(data)
    }
}

impl Payload for Block {
    fn pack(&self) -> Result<Vec<u8>> {
        self.payload(self.envelope.as_ref())
    }

    fn unpack(mut data: &[u8]) -> Result<Self> {
        let Header(depth, state, envelope) = serde_json::from_slice(cache::take(&mut data)?)?;
        ensure!(data.len().is_multiple_of(8), "truncated stereo block");
        let samples = data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        Ok(Self {
            samples,
            duck: f32::from_bits(depth),
            envelope,
            state,
        })
    }
}

pub(crate) fn wave_length(file: &std::path::Path) -> Result<u64> {
    let reader = WavReader::open(file)?;
    let s = reader.spec();
    ensure!(
        s.sample_rate == 48_000
            && (1..=2).contains(&s.channels)
            && reader.duration() > 0
            && matches!(
                (s.sample_format, s.bits_per_sample),
                (SampleFormat::Int, 16 | 24 | 32) | (SampleFormat::Float, 32)
            ),
        "expected nonempty 48 kHz mono/stereo PCM16/24/32 or float32 WAV"
    );
    Ok(reader.duration().into())
}

pub(crate) fn wave(project: &Project, s: &Stem) -> Result<Vec<f32>> {
    let bytes = fs::read(project.media(&s.source)?)?;
    ensure!(sha256(&bytes) == s.sha256, "changed WAV: {}", s.id);
    decode_wave(&bytes)
}

pub(crate) fn decode_wave(bytes: &[u8]) -> Result<Vec<f32>> {
    Ok(decode_with_channels(bytes)?.0)
}

pub(crate) fn decode_with_channels(bytes: &[u8]) -> Result<(Vec<f32>, usize)> {
    let mut wav = WavReader::new(Cursor::new(bytes)).context("expected 48 kHz WAV")?;
    let spec = wav.spec();
    ensure!(
        spec.sample_rate == 48000 && (1..=2).contains(&spec.channels),
        "expected mono/stereo 48 kHz WAV"
    );
    let pcm = match (spec.sample_format, spec.bits_per_sample) {
        (SampleFormat::Float, 32) => wav.samples::<f32>().collect::<hound::Result<Vec<f32>>>()?,
        (SampleFormat::Int, bits @ (16 | 24 | 32)) => {
            let norm = (1_u32 << (bits - 1)) as f32;
            wav.samples::<i32>()
                .map(|s| s.map(|v| v as f32 / norm))
                .collect::<hound::Result<_>>()?
        }
        _ => bail!("unsupported WAV depth; expected PCM16/24/32 or float32"),
    };
    ensure!(
        !pcm.is_empty() && pcm.iter().all(|v| v.is_finite()),
        "invalid PCM"
    );
    let stereo = if spec.channels == 1 {
        pcm.into_iter().flat_map(|x| [x, x]).collect()
    } else {
        pcm
    };
    Ok((stereo, usize::from(spec.channels)))
}

pub(crate) fn render(project: &Project, t: &Timeline, calibration: Calibration) -> Result<Sound> {
    let n = usize::try_from(t.samples()?)?;
    let mut media = BTreeMap::new();
    let mut state = MixState::default();
    let mut pcm = Vec::with_capacity(n * 2);
    let mut blocks = Vec::new();
    let mut pcm_keys = Vec::new();
    let mut remixed = Vec::new();
    let mut depth = 0f32;
    let mut duck_events = 0;
    let mut checked = BTreeSet::new();
    for s in t.stems.iter().filter(|s| mix::active(s, 0, n)) {
        if !checked.insert((&s.source, &s.sha256)) {
            continue;
        }
        ensure!(
            file_hash(&project.media(&s.source)?)? == s.sha256,
            "changed stem: {}",
            s.id
        );
    }
    for start in (0..n).step_by(BLOCK) {
        let len = BLOCK.min(n - start);
        let start = start as u64;
        let mut active: Vec<_> = t
            .stems
            .iter()
            .filter(|s| mix::active(s, start, len))
            .collect();
        active.sort_by_key(|s| &s.id);
        state
            .duck
            .retain(|id, _| active.iter().any(|s| s.duck.is_some() && &s.id == id));
        state.detectors.retain(|id, _| state.duck.contains_key(id));
        state
            .fx
            .retain(|id, _| active.iter().any(|s| !s.fx.is_empty() && &s.id == id));
        let id = if active.iter().any(|s| !s.fx.is_empty()) {
            key(
                "pcm48.stereo:fx1",
                &(
                    start,
                    len,
                    &active,
                    checkpoint(&state),
                    &state.detectors,
                    &state.fx,
                ),
            )?
        } else if active.iter().any(|s| s.duck.is_some()) {
            key(
                "pcm48.stereo:v3",
                &(start, len, &active, checkpoint(&state), &state.detectors),
            )?
        } else {
            key(
                "pcm48.stereo:v2",
                &(start, len, &active, checkpoint(&state)),
            )?
        };
        let block = cache::cached(&project.state, &id, || {
            for s in active {
                // Multiple cuts of one long score share one decoded WAV.
                if !media.contains_key(&s.sha256) {
                    media.insert(s.sha256.clone(), wave(project, s)?);
                }
                ensure!(
                    s.source_in + s.samples <= media[&s.sha256].len() as u64 / 2,
                    "not enough source samples for {}",
                    s.id
                );
            }
            let b = mix::mix_with(
                &t.stems,
                |s| media.get(&s.sha256).map(Vec::as_slice),
                start,
                len,
                &mut state,
            )?;
            Ok(Block {
                samples: b.pcm,
                duck: b.max_duck_db,
                envelope: (!state.fx.is_empty()
                    || !state.detectors.is_empty()
                    || b.duck_events > 0)
                    .then(|| Envelope {
                        fx: std::mem::take(&mut state.fx),
                        events: b.duck_events,
                        detectors: std::mem::take(&mut state.detectors),
                    }),
                state: checkpoint(&state),
            })
        })?;
        ensure!(
            block.value.samples.len() == len * 2,
            "invalid cached sample count"
        );
        if !block.hit {
            remixed.push([start, start + len as u64]);
        }
        blocks.push(block.value.print_digest(block.digest)?);
        let envelope = block.value.envelope.unwrap_or_default();
        state.detectors = envelope.detectors;
        state.fx = envelope.fx;
        duck_events += envelope.events;
        depth = depth.max(block.value.duck);
        pcm.extend(block.value.samples);
        pcm_keys.push(id);
        state.duck = block
            .value
            .state
            .into_iter()
            .map(|(k, x)| (k, f64::from_bits(x)))
            .collect();
    }
    let print = master::process(&mut pcm, &t.mastering, calibration)?;
    // A time-varying gain cannot be reconstructed by multiplying a seek
    // range by a scalar. Pin the actual mastered blocks for random reads.
    if t.mastering.limiter() || !t.mastering.fx.is_empty() {
        let recipe = key("master48:v1", &(&blocks, &t.mastering, calibration))?;
        for (i, samples) in pcm.chunks(2 * BLOCK).enumerate() {
            let id = key("master-block:v1", &(&recipe, i))?;
            let block = cache::cached(&project.state, &id, || {
                Ok(Block {
                    samples: samples.to_vec(),
                    ..Default::default()
                })
            })?;
            blocks[i] = block.digest;
            pcm_keys[i] = id;
        }
    }
    let [n_gain, d_gain] = t.mastering.gain_ratio;
    let master = n_gain as f32 / d_gain as f32;
    let reduction_db = print.reduction_db;
    let id = key(
        "aac-lc.192k:v1",
        &(
            codec::identity()?,
            n,
            &blocks,
            master.to_bits(),
            reduction_db.to_bits(),
        ),
    )?;
    let aac = cache::cached(&project.state, &id, || codec::audio(&pcm))?;
    let proof = SoundProof {
        mastering: t.mastering.clone(),
        samples: n as u64,
        meter: print.meter,
        master_gain_db: print.gain_db,
        calibration,
        duck_events,
        max_duck_db: depth,
        reduction_db,
        blocks,
        pcm_keys,
        aac: aac.digest,
    };
    Ok(Sound {
        proof,
        pcm,
        audio: aac.value,
        remixed,
        encoded: !aac.hit,
    })
}

/// Snapshot-pinned stereo playback source. Pull small ranges on the host's
/// decode worker, then advance `time::Playback` from the device callback.
/// Seeking reads only intersecting blocks; obsolete edits can finish playing.
pub struct AudioSource {
    pub revision: u64,
    pub samples: u64,
    pub(crate) root: std::path::PathBuf,
    pub(crate) proof: SoundProof,
}

impl AudioSource {
    pub fn read(&self, start: u64, len: usize) -> Result<Vec<f32>> {
        let end = start.checked_add(len as u64).context("sample overflow")?;
        ensure!(
            end <= self.samples && len <= 480_000,
            "audio range outside cut or over ten seconds"
        );
        let mut dst = Vec::with_capacity(len * 2);
        let mut pos = start as usize;
        let gain = 10f64.powf(-self.proof.reduction_db / 20.0) as f32;
        let [n, d] = self.proof.mastering.gain_ratio;
        let master = n as f32 / d as f32;
        while pos < end as usize {
            let i = pos / BLOCK;
            let id = self.proof.pcm_keys.get(i).context("missing block key")?;
            let b =
                cache::cached::<Block>(&self.root, id, || bail!("missing PCM block {i}; rebuild"))?;
            ensure!(
                self.proof.blocks.get(i) == Some(&b.value.print_digest(b.digest)?),
                "PCM block mismatch"
            );
            let from = pos % BLOCK;
            let count = (end as usize - pos).min(BLOCK - from);
            let data = b
                .value
                .samples
                .get(from * 2..(from + count) * 2)
                .context("short PCM block")?;
            if self.proof.mastering.limiter() || !self.proof.mastering.fx.is_empty() {
                dst.extend_from_slice(data);
            } else {
                dst.extend(data.iter().map(|s| s * master * gain));
            }
            pos += count;
        }
        Ok(dst)
    }
}
