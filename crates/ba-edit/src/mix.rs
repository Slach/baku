//! Sample-exact stereo 48 kHz block mixer: inserts -> gain/automation -> fades -> voice-keyed duck ->
//! constant-power pan -> sum. Carrying [`MixState`] makes block splits bit-identical; inactive
//! stems drop their state, so block keys need only [`active`] stems. No limiter or IO.
use anyhow::{Result, anyhow, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub const SAMPLE_RATE: u32 = 48_000;
const SR: f64 = SAMPLE_RATE as f64;
const SNAP: f64 = 1e-9;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    #[default]
    Dialogue,
    Music,
    Sfx,
    Ambience,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Stem {
    pub id: String,
    pub role: Role,
    pub source: String,
    pub media: Option<String>,
    pub sha256: String,
    pub at: i64,
    pub source_in: u64,
    pub samples: u64,
    #[serde(skip_serializing_if = "is_default")]
    pub gain_db: f32,
    #[serde(skip_serializing_if = "is_default")]
    pub fade_in_ms: u32,
    #[serde(skip_serializing_if = "is_default")]
    pub fade_out_ms: u32,
    #[serde(skip_serializing_if = "is_default")]
    pub fade_curve: Fade,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub silence: Vec<[u64; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub duck_ranges: Vec<DuckRange>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fx: Vec<crate::dsp::Fx>,
    pub gain_ratio: [u32; 2],
    pub fade_in: u32,
    pub fade_out: u32,
    pub duck: Option<Duck>,
    pub doppler: Option<Doppler>,
    pub pan: f32,
    pub automation: Automation,
}
// Keep pre-existing project and media keys stable for omitted controls.
fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fade {
    #[default]
    Linear,
    Exponential,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DuckRange {
    pub at: [u64; 2],
    pub duck_db: f32,
}

impl Stem {
    fn trim(&self) -> f64 {
        self.gain_ratio[0] as f64 / self.gain_ratio[1] as f64 * ratio(self.gain_db)
    }
}

fn ratio(db: f32) -> f64 {
    10f64.powf(f64::from(db) / 20.)
}

impl Default for Stem {
    fn default() -> Self {
        Self {
            id: String::new(),
            role: Role::Dialogue,
            source: String::new(),
            media: None,
            sha256: String::new(),
            at: 0,
            source_in: 0,
            samples: 0,
            gain_db: 0.,
            fade_in_ms: 0,
            fade_out_ms: 0,
            fade_curve: Fade::Linear,
            silence: vec![],
            duck_ranges: vec![],
            fx: vec![],
            gain_ratio: [1, 1],
            fade_in: 0,
            fade_out: 0,
            duck: None,
            doppler: None,
            pan: 0.0,
            automation: Automation::default(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Duck {
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duck_db: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attack_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headroom_db: Option<f32>,
    pub depth_db: f32,
    pub threshold_db: f32,
    pub attack: u32,
    pub release: u32,
}
impl Default for Duck {
    fn default() -> Self {
        Self {
            key: String::new(),
            duck_db: None,
            attack_ms: None,
            release_ms: None,
            hold_ms: None,
            headroom_db: None,
            depth_db: 6.0,
            threshold_db: -30.0,
            attack: 960,
            release: 24_000,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Doppler {
    pub apex: i64,
    pub speed: f32,
    pub closest: f32,
    pub sound_speed: f32,
}
impl Default for Doppler {
    fn default() -> Self {
        Self {
            apex: 0,
            speed: 0.0,
            closest: 1.0,
            sound_speed: 343.0,
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Automation {
    pub gain: Vec<Knot>,
    pub pan: Vec<Knot>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Knot {
    pub at: u64,
    pub value: f32,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MixState {
    pub duck: BTreeMap<String, f64>,
    pub detectors: BTreeMap<String, Detector>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) fx: BTreeMap<String, crate::dsp::Chain>,
}

impl MixState {
    // Both the cache recipe and ordered summation use ID-sorted active cues.
    pub(crate) fn retain(&mut self, order: &[&Stem]) {
        self.duck.retain(|id, _| {
            order
                .binary_search_by_key(&id, |s| &s.id)
                .is_ok_and(|i| order[i].duck.is_some())
        });
        self.detectors.retain(|id, _| self.duck.contains_key(id));
        self.fx.retain(|id, _| {
            order
                .binary_search_by_key(&id, |s| &s.id)
                .is_ok_and(|i| !order[i].fx.is_empty())
        });
    }
}

// Store floating point checkpoints as bits: JSON decimal round trips must
// never change the next block's envelope or cache key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Detector {
    held: u32,
    engaged: bool,
    key_peak: u64,
    bed_peak: u64,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MixBlock {
    pub pcm: Vec<f32>,
    pub max_duck_db: f32,
    pub duck_events: u64,
}
fn valid_ranges(mut ranges: impl Iterator<Item = [u64; 2]>) -> bool {
    let mut previous = 0;
    ranges.all(|[a, b]| {
        let valid = previous <= a && a < b;
        previous = b;
        valid
    })
}

pub fn validate(stems: &[Stem]) -> Result<()> {
    let mut by_id: BTreeMap<&str, &Stem> = BTreeMap::new();
    for s in stems {
        ensure!(
            !s.id.is_empty() && by_id.insert(s.id.as_str(), s).is_none(),
            "stem id"
        );
        ensure!(
            !s.source.is_empty()
                && s.sha256.len() == 64
                && s.sha256.bytes().all(|b| b.is_ascii_hexdigit()),
            "stem {:?}: source",
            s.id
        );
        ensure!(
            s.samples > 0
                && s.source_in.checked_add(s.samples).is_some()
                && s.gain_ratio[1] != 0
                && s.gain_ratio[0] as f64 / (s.gain_ratio[1] as f64) <= 64.0
                && (-120.0..=36.0).contains(&s.gain_db)
                && (s.fade_in == 0 || s.fade_in_ms == 0)
                && (s.fade_out == 0 || s.fade_out_ms == 0)
                && s.fade_in as u64
                    + s.fade_out as u64
                    + 48 * (u64::from(s.fade_in_ms) + u64::from(s.fade_out_ms))
                    <= s.samples
                && s.pan.is_finite()
                && (-1.0..=1.0).contains(&s.pan),
            "stem {:?}: placement",
            s.id
        );
        ensure!(
            valid_ranges(s.silence.iter().copied())
                && valid_ranges(s.duck_ranges.iter().map(|r| r.at)),
            "stem {:?}: expected sorted non-overlapping [start,end) sample ranges",
            s.id
        );
        ensure!(
            s.duck_ranges
                .iter()
                .all(|r| (-120.0..0.0).contains(&r.duck_db)),
            "stem {:?}: expected negative duck_db",
            s.id
        );
        crate::dsp::validate(&s.fx)?;
        for (ks, lo, hi) in [
            (&s.automation.gain, 0.0, 64.0),
            (&s.automation.pan, -1.0, 1.0),
        ] {
            ensure!(
                ks.windows(2).all(|w| w[0].at < w[1].at)
                    && ks.iter().all(|k| k.at <= s.samples
                        && k.value.is_finite()
                        && (lo..=hi).contains(&k.value)),
                "stem {:?}: automation",
                s.id
            );
        }
        if let Some(d) = &s.duck {
            ensure!(
                d.duck_db
                    .is_none_or(|db| (-60.0..0.).contains(&db) && d.depth_db == 6.)
                    && d.attack_ms.is_none_or(|ms| ms <= 10_000 && d.attack == 960)
                    && d.release_ms
                        .is_none_or(|ms| ms <= 10_000 && d.release == 24_000)
                    && d.hold_ms.is_none_or(|ms| ms <= 10_000)
                    && d.headroom_db.is_none_or(|db| (0.0..=60.0).contains(&db))
                    && d.depth_db.is_finite()
                    && d.depth_db > 0.0
                    && d.depth_db <= 60.0
                    && d.threshold_db.is_finite()
                    && (-120.0..=0.0).contains(&d.threshold_db)
                    && d.attack as u64 <= 480_000
                    && d.release as u64 <= 480_000,
                "stem {:?}: duck",
                s.id
            );
        }
        if let Some(d) = &s.doppler {
            ensure!(
                d.closest.is_finite()
                    && d.closest > 0.0
                    && d.sound_speed.is_finite()
                    && d.sound_speed > 0.0
                    && d.speed.is_finite()
                    && d.speed.abs() < d.sound_speed
                    && d.apex >= 0
                    && d.apex as u64 <= s.samples,
                "stem {:?}: doppler",
                s.id
            );
        }
    }
    let any_key = stems.iter().any(is_key);
    for s in stems {
        if let Some(d) = &s.duck {
            ensure!(
                if d.key.is_empty() {
                    any_key
                } else {
                    by_id.get(d.key.as_str()).is_some_and(|k| is_key(k))
                },
                "stem {:?}: duck needs a dialogue key with no duck of its own",
                s.id
            );
        }
    }
    Ok(())
}
pub fn active(stem: &Stem, start: u64, len: usize) -> bool {
    let (a, b) = (stem.at as i128, stem.at as i128 + stem.samples as i128);
    len > 0 && a < start as i128 + len as i128 && b > (start as i128)
}
pub(crate) fn is_key(s: &Stem) -> bool {
    s.role == Role::Dialogue && s.duck.is_none()
}

// Pre-fader record-clock detector inputs. A bed's threshold, hold, release,
// headroom and history are private; only the dry peaks can be shared.
#[derive(Default)]
pub(crate) struct Keys {
    start: u64,
    all: Vec<[f64; 2]>,
    named: BTreeMap<String, (u64, Vec<[f64; 2]>)>,
}

impl Keys {
    pub(crate) fn new<'a>(
        order: &[&Stem],
        media: impl Fn(&Stem) -> Option<&'a [f32]>,
        start: u64,
        len: usize,
    ) -> Result<Self> {
        let wanted: std::collections::BTreeSet<_> = order
            .iter()
            .filter_map(|s| s.duck.as_ref().map(|d| d.key.as_str()))
            .collect();
        let mut keys = Self {
            start,
            ..Default::default()
        };
        if wanted.is_empty() {
            return Ok(keys);
        }
        if wanted.contains("") {
            keys.all.resize(len, [0.; 2]);
        }
        for &key in order {
            let named = wanted.contains(key.id.as_str());
            if !is_key(key) || (!named && keys.all.is_empty()) {
                continue;
            }
            let buf = media(key).ok_or_else(|| anyhow!("missing detector {:?}", key.id))?;
            let trim = key.trim();
            let (from, to) = span(key, start, len);
            let mut peaks = Vec::new();
            if named {
                peaks.reserve_exact((to - from) as usize);
            }
            for t in from..to {
                let (l, r) = source_sample(buf, key, t);
                let level = l.abs().max(r.abs());
                if named {
                    peaks.push([level, level * trim]);
                }
                if let Some([raw, post]) = keys.all.get_mut((t - start) as usize) {
                    *raw = raw.max(level);
                    *post = post.max(level * trim);
                }
            }
            if named {
                keys.named.insert(key.id.clone(), (from, peaks));
            }
        }
        Ok(keys)
    }
    fn bus(&self, name: &str) -> (u64, &[[f64; 2]]) {
        if name.is_empty() {
            (self.start, &self.all)
        } else {
            self.named
                .get(name)
                .map_or((0, &[][..]), |(at, v)| (*at, v.as_slice()))
        }
    }
}

fn span(s: &Stem, start: u64, len: usize) -> (u64, u64) {
    let lo = (start as i128).max(s.at as i128);
    let hi = (start as i128 + len as i128).min(s.at as i128 + s.samples as i128);
    if hi <= lo {
        (0, 0)
    } else {
        (lo as u64, hi as u64)
    }
}

struct DuckState<'a> {
    keys: (u64, &'a [[f64; 2]]),
    threshold: f64,
    depth: f64,
    attack: f64,
    release: f64,
    hold: u32,
    headroom: Option<f64>,
    gain: f64,
    detector: Detector,
}

impl DuckState<'_> {
    fn step(&mut self, t: u64, bed: f64, events: &mut u64) -> f64 {
        let (at, peaks) = self.keys;
        let [level, peak] = t
            .checked_sub(at)
            .and_then(|i| peaks.get(i as usize))
            .copied()
            .unwrap_or_default();
        let hot = level > self.threshold;
        let det = &mut self.detector;
        let engaged = hot || det.held > 0;
        *events += u64::from(engaged && !det.engaged);
        det.engaged = engaged;
        det.held = if hot {
            self.hold
        } else {
            det.held.saturating_sub(1)
        };
        let mut target = if engaged { self.depth } else { 1. };
        if let Some(margin) = self.headroom {
            // Stereo peak followers (100 ms decay), independent of waveform
            // zero crossings. Freeze the last key level through the hold.
            let decay = coef(4800);
            let k = f64::from_bits(det.key_peak);
            let k = if !hot && engaged {
                k
            } else {
                peak.max(k * decay)
            };
            let b = bed.max(f64::from_bits(det.bed_peak) * decay);
            det.key_peak = k.to_bits();
            det.bed_peak = b.to_bits();
            if engaged && b > 0. {
                target = target.min(k * margin / b);
            }
        }
        let c = if target < self.gain {
            self.attack
        } else {
            self.release
        };
        let next = target + (self.gain - target) * c;
        self.gain = if target >= 1. && (next - 1.).abs() <= SNAP {
            1.
        } else {
            next
        };
        self.gain
    }
}

/// Source-time interpolation belongs before the split into audible signal
/// and pre-gain detector: both hear the same event at the same record sample.
fn source_sample(buf: &[f32], s: &Stem, t: u64) -> (f64, f64) {
    let local = t as i128 - s.at as i128;
    let frames = buf.len() / 2;
    if local < 0 || local >= s.samples as i128 {
        return (0., 0.);
    }
    if s.doppler.is_some() {
        return read_linear(buf, frames, source_frame_at(s, t));
    }
    let idx = s.source_in as i128 + local;
    if idx >= frames as i128 {
        return (0., 0.);
    }
    let i = idx as usize * 2;
    (buf[i] as f64, buf[i + 1] as f64)
}
pub fn mix_block(
    stems: &[Stem],
    media: &BTreeMap<String, Vec<f32>>,
    start: u64,
    len: usize,
    state: &mut MixState,
) -> Result<MixBlock> {
    mix_with(
        stems,
        |s| media.get(&s.id).map(Vec::as_slice),
        start,
        len,
        u64::MAX,
        state,
    )
}

pub(crate) fn mix_with<'a>(
    stems: &[Stem],
    media: impl Fn(&Stem) -> Option<&'a [f32]>,
    start: u64,
    len: usize,
    end: u64,
    state: &mut MixState,
) -> Result<MixBlock> {
    if len == 0 {
        return Ok(MixBlock::default());
    }
    let mut order: Vec<&Stem> = stems.iter().filter(|s| active(s, start, len)).collect();
    order.sort_unstable_by(|a, b| a.id.cmp(&b.id));
    let mut duck_events = 0;
    let mut acc = vec![0.0f64; len * 2];
    let mut min_duck = 1.0f64;
    let keys = Keys::new(&order, &media, start, len)?;
    let block = Window {
        start,
        len,
        end,
        keys: &keys,
    };
    for &s in &order {
        let buf = media(s).ok_or_else(|| anyhow!("missing media for {:?}", s.id))?;
        let (events, scale) = block.channel(s, buf, state, |t, [dl, dr]| {
            let o = (t - start) as usize * 2;
            acc[o] += dl;
            acc[o + 1] += dr;
            Ok(())
        })?;
        duck_events += events;
        min_duck = min_duck.min(scale);
    }
    state.retain(&order);
    ensure!(
        acc.iter().all(|x| x.abs() <= f64::from(f32::MAX)),
        "post-fader mix overflow"
    );
    Ok(MixBlock {
        duck_events,
        pcm: acc.into_iter().map(|x| x as f32).collect(),
        max_duck_db: if min_duck > 0.0 && min_duck < 1.0 {
            (-20.0 * min_duck.log10()) as f32
        } else {
            0.0
        },
    })
}
pub(crate) struct Window<'a> {
    pub start: u64,
    pub len: usize,
    pub end: u64,
    pub keys: &'a Keys,
}

impl Window<'_> {
    // Same strip for the ordered mix and independent pre-master exports.
    pub(crate) fn channel(
        &self,
        s: &Stem,
        buf: &[f32],
        state: &mut MixState,
        mut tap: impl FnMut(u64, [f64; 2]) -> Result<()>,
    ) -> Result<(u64, f64)> {
        ensure!(buf.len().is_multiple_of(2), "stem {:?}: media", s.id);
        let (from, to) = span(s, self.start, self.len);
        let mut duck_events = 0;
        let mut min_duck = 1f64;
        // Read ahead only within this cue: the content pin and all mapping
        // parameters are already part of the active block's recipe.
        let processed = if s.fx.is_empty() {
            None
        } else {
            Some(state.fx.entry(s.id.clone()).or_default().render(
                &s.fx,
                (to - from) as usize,
                |i| {
                    let t = from.checked_add(i as u64)?;
                    if t >= self.end || t as i128 >= s.at as i128 + s.samples as i128 {
                        return None;
                    }
                    let (l, r) = source_sample(buf, s, t);
                    Some([l, r])
                },
            )?)
        };
        let base = s.trim();
        let (pl, pr) = pan_gains(s.pan as f64);
        let mut duck = None;
        if let Some(d) = &s.duck {
            duck = Some(DuckState {
                keys: self.keys.bus(&d.key),
                threshold: ratio(d.threshold_db),
                depth: ratio(d.duck_db.unwrap_or(-d.depth_db)),
                attack: coef(d.attack_ms.map_or(d.attack, |x| x.saturating_mul(48))),
                release: coef(d.release_ms.map_or(d.release, |x| x.saturating_mul(48))),
                // Bridge speech zero crossings. A legacy keyed depth_db
                // detector had no hold, so preserve that exact envelope.
                hold: d
                    .hold_ms
                    .unwrap_or(if d.duck_db.is_some() || d.key.is_empty() {
                        80
                    } else {
                        0
                    })
                    .saturating_mul(48),
                headroom: d.headroom_db.map(|db| ratio(-db)),
                detector: state.detectors.get(&s.id).copied().unwrap_or_default(),
                gain: state
                    .duck
                    .get(&s.id)
                    .copied()
                    .unwrap_or(1.0)
                    .clamp(0.0, 1.0),
            });
        }
        let auto_gain = !s.automation.gain.is_empty();
        let auto_pan = !s.automation.pan.is_empty();
        let mut ranges = s
            .duck_ranges
            .iter()
            .skip_while(|r| r.at[1] <= from)
            .peekable();
        let mut mutes = s.silence.iter().skip_while(|r| r[1] <= from).peekable();
        let mut explicit = 1.;
        for t in from..to {
            let local = (t as i128 - s.at as i128) as u64;
            let (l, r) = match &processed {
                Some(pcm) => pcm[(t - from) as usize].into(),
                None => source_sample(buf, s, t),
            };
            let gain =
                base * if auto_gain {
                    curve(&s.automation.gain, local as f64, 1.0)
                } else {
                    1.0
                } * fade_gain(s, local);
            let (gl, gr) = if auto_pan {
                pan_gains(curve(&s.automation.pan, local as f64, s.pan as f64))
            } else {
                (pl, pr)
            };
            let (mut dl, mut dr) = (l * gain * gl, r * gain * gr);
            let auto = duck.as_mut().map_or(1., |run| {
                run.step(t, dl.abs().max(dr.abs()), &mut duck_events)
            });
            if ranges.peek().is_some_and(|r| t >= r.at[1]) {
                ranges.next();
                explicit = 1.;
            }
            if let Some(r) = ranges.peek()
                && t == r.at[0].max(from)
            {
                explicit = ratio(r.duck_db);
                duck_events += u64::from(t == r.at[0].max(s.at.max(0) as u64));
            }
            let mut scale = auto.min(explicit);
            min_duck = min_duck.min(scale);
            if mutes.peek().is_some_and(|r| t >= r[1]) {
                mutes.next();
            }
            if mutes.peek().is_some_and(|r| t >= r[0]) {
                scale = 0.;
            }
            dl *= scale;
            dr *= scale;
            tap(t, [dl, dr])?;
        }
        if let Some(run) = duck {
            state.duck.insert(s.id.clone(), run.gain);
            state.detectors.insert(s.id.clone(), run.detector);
        }

        Ok((duck_events, min_duck))
    }
}

pub fn source_frame_at(stem: &Stem, record: u64) -> f64 {
    let at = stem.at as f64;
    let local = record as f64 - at;
    let mapped = match &stem.doppler {
        None => local,
        Some(d) => emission(stem.at as f64 + d.apex as f64, record as f64, d) - at,
    };
    stem.source_in as f64 + mapped
}
fn emission(apex: f64, record: f64, d: &Doppler) -> f64 {
    let (c, v, dist) = (d.sound_speed as f64, d.speed as f64, d.closest as f64);
    let tau = (record - apex) / SR;
    let a = c * c - v * v;
    if a <= f64::EPSILON || dist <= 0.0 || !tau.is_finite() {
        return record;
    }
    let b = 2.0 * (dist * c + v * v * tau);
    let cc = -(v * v * tau * tau);
    let root = (b * b - 4.0 * a * cc).max(0.0).sqrt();
    let k = if b >= 0.0 {
        -2.0 * cc / (b + root)
    } else {
        (-b + root) / (2.0 * a)
    };
    record - k * SR
}
fn coef(tau: u32) -> f64 {
    if tau == 0 {
        0.0
    } else {
        (-1.0 / tau as f64).exp()
    }
}
fn fade_gain(stem: &Stem, local: u64) -> f64 {
    let mut g = 1.0;
    let fi = stem.fade_in as u64 + u64::from(stem.fade_in_ms) * 48;
    if fi > 0 && local < fi {
        g *= local as f64 / fi as f64;
    }
    let fo = stem.fade_out as u64 + u64::from(stem.fade_out_ms) * 48;
    if fo > 0 && stem.samples - local <= fo {
        let left = stem.samples.saturating_sub(local).min(fo);
        g *= left.saturating_sub(1) as f64 / fo.saturating_sub(1).max(1) as f64;
    }
    match stem.fade_curve {
        Fade::Linear => g,
        Fade::Exponential => (5.0 * g).exp_m1() / 5f64.exp_m1(),
    }
}
fn curve(ks: &[Knot], x: f64, default: f64) -> f64 {
    if ks.is_empty() {
        return default;
    }
    let (first, last) = (ks[0], ks[ks.len() - 1]);
    if x <= first.at as f64 {
        return first.value as f64;
    }
    if x >= last.at as f64 {
        return last.value as f64;
    }
    let i = ks.partition_point(|k| (k.at as f64) <= x);
    let (a, b) = (ks[i - 1], ks[i]);
    let span = b.at as f64 - a.at as f64;
    if span <= 0.0 {
        return b.value as f64;
    }
    a.value as f64 + (b.value as f64 - a.value as f64) * ((x - a.at as f64) / span)
}
fn pan_gains(pan: f64) -> (f64, f64) {
    let theta = (pan.clamp(-1.0, 1.0) + 1.0) * std::f64::consts::FRAC_PI_4;
    (
        (std::f64::consts::SQRT_2 * theta.cos()).clamp(0.0, 1.0),
        (std::f64::consts::SQRT_2 * theta.sin()).clamp(0.0, 1.0),
    )
}
fn read_linear(buf: &[f32], frames: usize, pos: f64) -> (f64, f64) {
    if !(0.0..frames as f64).contains(&pos) {
        return (0.0, 0.0);
    }
    let i = pos.floor() as usize;
    let f = pos - i as f64;
    let (l0, r0) = (buf[2 * i] as f64, buf[2 * i + 1] as f64);
    let (l1, r1) = if i + 1 < frames {
        (buf[2 * i + 2] as f64, buf[2 * i + 3] as f64)
    } else {
        (0.0, 0.0)
    };
    (l0 + (l1 - l0) * f, r0 + (r1 - r0) * f)
}
#[cfg(test)]
mod tests {
    use super::*;

    fn stem(id: &str, n: u64) -> Stem {
        Stem {
            id: id.into(),
            source: "x.wav".into(),
            sha256: "0".repeat(64),
            samples: n,
            ..Stem::default()
        }
    }
    fn flat(n: usize, v: f32) -> Vec<f32> {
        vec![v; 2 * n]
    }
    fn mk(items: &[(&Stem, Vec<f32>)]) -> BTreeMap<String, Vec<f32>> {
        items
            .iter()
            .map(|(s, b)| (s.id.clone(), b.clone()))
            .collect()
    }
    fn run(stems: &[Stem], m: &BTreeMap<String, Vec<f32>>, n: usize) -> MixBlock {
        mix_block(stems, m, 0, n, &mut MixState::default()).unwrap()
    }

    #[test]
    fn gain_fade_and_pan() {
        let mut s = stem("s", 16);
        s.gain_ratio = [6, 5];
        s.fade_in = 4;
        s.fade_out = 4;
        s.pan = -1.0;
        let m = mk(&[(&s, flat(16, 0.8))]);
        let b = run(&[s], &m, 16);
        assert!((b.pcm[8] - 0.96).abs() < 1e-6);
        assert_eq!((b.pcm[0], b.pcm[30], b.pcm[31]), (0.0, 0.0, 0.0));
        assert!((20.0 * (b.pcm[8] as f64 / 0.8).log10() - 1.583625).abs() < 1e-4);
    }

    #[test]
    fn doppler_apex_and_pitch() {
        let mut s = stem("d", 3000);
        s.at = 1000;
        s.source_in = 1000;
        s.doppler = Some(Doppler {
            apex: 1000,
            speed: 34.3,
            closest: 0.001,
            sound_speed: 343.0,
        });
        assert!((source_frame_at(&s, 2000) - 2000.0).abs() < 1e-9);
        let (a, b) = (
            source_frame_at(&s, 1501) - source_frame_at(&s, 1500),
            source_frame_at(&s, 2501) - source_frame_at(&s, 2500),
        );
        assert!((1.05..1.2).contains(&a) && (0.8..0.95).contains(&b));
        let m = mk(&[(&s, (0..8000).flat_map(|i| [i as f32 / 1000.0; 2]).collect())]);
        assert_eq!(run(&[s], &m, 3000).pcm[4000], 2.0);
    }

    #[test]
    fn duck_depth_alignment_and_release() {
        let mut v = stem("v", 48_000);
        v.at = 48_000;
        v.source_in = 14_400;
        v.gain_ratio = [0, 1]; // isolate the bed; the detector is pre-gain
        let mut d = stem("d", 144_000);
        d.role = Role::Music;
        d.duck = Some(Duck {
            key: "v".into(),
            depth_db: 6.0,
            threshold_db: -20.0,
            attack: 0,
            release: 48,
            ..Default::default()
        });
        let mut vb = vec![0.0f32; 62_400 * 2];
        for i in 14_400..62_400 {
            vb[2 * i] = 0.5;
            vb[2 * i + 1] = 0.5;
        }
        let m = mk(&[(&v, vb), (&d, flat(144_000, 1.0))]);
        let stems = [v, d];
        let mut st = MixState::default();
        assert_eq!(
            mix_block(&stems, &m, 0, 48_000, &mut st)
                .unwrap()
                .max_duck_db,
            0.0
        );
        let b = mix_block(&stems, &m, 48_000, 48_000, &mut st).unwrap();
        assert!((b.max_duck_db - 6.0).abs() < 1e-3);
        assert!((b.pcm[0] as f64 - 10f64.powf(-0.3)).abs() < 1e-6);
        let tail = mix_block(&stems, &m, 96_000, 48_000, &mut st).unwrap();
        assert!((tail.pcm[95_998] - 1.0).abs() < 1e-9 && st.duck["d"] == 1.0);
    }

    #[test]
    fn split_invariance() {
        let mut bed = stem("bed", 3000);
        bed.gain_ratio = [6, 5];
        bed.pan = 0.25;
        bed.fade_in = 40;
        bed.automation.gain = vec![
            Knot { at: 0, value: 1.0 },
            Knot {
                at: 1500,
                value: 0.7,
            },
        ];
        bed.duck = Some(Duck {
            key: "v".into(),
            depth_db: 4.0,
            threshold_db: -40.0,
            attack: 80,
            release: 600,
            ..Default::default()
        });
        let mut v = stem("v", 1000);
        v.at = 300;
        v.source_in = 100;
        let mut fly = stem("fly", 1200);
        fly.at = 400;
        fly.doppler = Some(Doppler {
            apex: 600,
            speed: 20.0,
            closest: 0.5,
            sound_speed: 343.0,
        });
        let m = mk(&[
            (&bed, flat(3000, 0.3)),
            (
                &v,
                (0..1400)
                    .map(|i| (i * 37) as f32 % 100.0 / 100.0 - 0.5)
                    .flat_map(|x| [x, -x])
                    .collect(),
            ),
            (&fly, flat(1200, 0.2)),
        ]);
        let stems = [bed, v, fly];
        let full = run(&stems, &m, 3000);
        let mut st = MixState::default();
        let mut pcm = Vec::new();
        for (s, n) in [(0, 1), (1, 399), (400, 1100), (1500, 1499), (2999, 1)] {
            pcm.extend(mix_block(&stems, &m, s, n, &mut st).unwrap().pcm);
        }
        assert!(
            pcm.iter()
                .zip(&full.pcm)
                .all(|(a, b)| a.to_bits() == b.to_bits())
        );
    }
}
