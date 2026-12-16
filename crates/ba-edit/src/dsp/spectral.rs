//! Stereo-linked log-spectral amplitude estimator. The input clock leads the
//! presentation clock by the overlap plus the unconsumed portion of a hop.
//! Both clocks advance only in integer samples, even for non-hop-sized reads.
use rustfft::{Fft, FftDirection, algorithm::Radix4, num_complex::Complex64};
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, f64::consts::PI, sync::LazyLock};

const N: usize = 2048;
const HOP: usize = N / 4;
pub(crate) const LOOKAHEAD: usize = N - 1;
const OVERLAP: usize = N - HOP;
const BINS: usize = N / 2 + 1;
const EPS: f64 = 1e-24;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Spectral {
    input: Vec<[u64; 2]>,
    sum: Vec<[u64; 2]>,
    pending: Vec<[u64; 2]>,
    bins: Vec<Bin>,
    hops: usize,
    #[serde(default)]
    active: usize,
}

// Store IEEE bits, including the decision-directed prior, across cache hits.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Bin {
    first: Minimum,
    second: Minimum,
    noise: u64,
    prior: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Minimum {
    smoothed: u64,
    current: u64,
    previous: u64,
}

impl Minimum {
    fn update(&mut self, power: f64, age: usize) -> f64 {
        let smooth = if age == 0 {
            power
        } else {
            0.8 * f64::from_bits(self.smoothed) + 0.2 * power
        };
        self.smoothed = smooth.to_bits();
        if age.is_multiple_of(384) {
            self.previous = if age == 0 {
                self.smoothed
            } else {
                self.current
            };
            self.current = self.smoothed;
        }
        self.current = self.current.min(self.smoothed);
        smooth / f64::from_bits(self.current.min(self.previous)).max(EPS)
    }
}

// Exponential integral E1(x): convergent series near zero and the
// Abramowitz & Stegun 5.1.56 rational approximation for x >= 1.
fn e1(x: f64) -> f64 {
    if x < 1. {
        let mut sum = -std::f64::consts::EULER_GAMMA - x.ln();
        let mut term = 1.;
        for i in 1..=5 {
            term *= -x / i as f64;
            sum -= term / i as f64;
        }
        // For x <= .005, E1 > 4 and term 6 is at most
        // .005^6 / (6 * 6!) < 4e-18. Each remaining addend is
        // smaller than half an ulp, so none changes the legacy sum.
        if x <= 0.005 {
            return sum;
        }
        for i in 6..=10 {
            term *= -x / i as f64;
            sum -= term / i as f64;
        }
        sum
    } else {
        let p = (((x + 8.5733287401) * x + 18.059016973) * x + 8.6347608925) * x + 0.2677737343;
        let q = (((x + 9.5733223454) * x + 25.6329561486) * x + 21.0996530827) * x + 3.9584969228;
        (-x).exp() * p / (x * q)
    }
}

impl Bin {
    fn gain(&mut self, power: f64, background: f64, age: usize, floor: f64) -> f64 {
        // IMCRA variant: second minima exclude probable signal bins from
        // the frequency smoother. Freeze adaptation on a transient.
        let contrast = self.second.update(background, age);
        let presence = ((contrast - 1.6) / 2.).clamp(0., 1.);
        let mut noise = f64::from_bits(self.noise);
        if age == 0 {
            noise = background;
        } else {
            let speed = if age < 20 { 0.2 } else { 0.035 };
            let weight = speed * (1. - presence);
            noise += weight * (power - noise);
        }
        self.noise = noise.max(EPS).to_bits();
        let post = (power / (1.7 * noise).max(EPS)).clamp(1e-10, 1e10);
        let prior = (0.97 * f64::from_bits(self.prior) + 0.03 * (post - 1.).max(0.)).max(1e-5);
        let w = prior / (1. + prior);
        let gain = (w * (0.5 * e1(w * post)).exp()).min(1.);
        self.prior = (gain * gain * post).to_bits();
        gain.max(floor)
    }
}

// Keep the original scalar radix order and f64 window. A different FFT
// factorization changes rounding in the decision-directed feedback path.
struct Plans {
    forward: Radix4<f64>,
    inverse: Radix4<f64>,
    window: [f64; N],
    scale: f64,
}
static PLANS: LazyLock<Plans> = LazyLock::new(|| {
    let window = std::array::from_fn(|i| {
        ((i as f64 + 0.5) * PI / N as f64).sin() * std::f64::consts::FRAC_1_SQRT_2
    });
    Plans {
        forward: Radix4::new(N, FftDirection::Forward),
        inverse: Radix4::new(N, FftDirection::Inverse),
        scale: scale(&window),
        window,
    }
});
fn scale(support: &[f64]) -> f64 {
    0.5 * (N as f64 / 4.) / support.iter().map(|w| w * w).sum::<f64>()
}

struct Workspace {
    time: Vec<Complex64>,
    scratch: Vec<Complex64>,
    channels: [Vec<Complex64>; 2],
}
thread_local! {
    static WORK: RefCell<Workspace> = RefCell::new(Workspace::new());
}

impl Workspace {
    fn new() -> Self {
        let len = PLANS
            .forward
            .get_outofplace_scratch_len()
            .max(PLANS.inverse.get_outofplace_scratch_len());
        Self {
            time: vec![Complex64::default(); N],
            scratch: vec![Complex64::default(); len],
            channels: std::array::from_fn(|_| vec![Complex64::default(); N]),
        }
    }
}

impl Spectral {
    pub(super) fn render(
        &mut self,
        len: usize,
        strength: f64,
        floor: f64,
        mut read: impl FnMut(usize) -> [f64; 2],
    ) -> Vec<[f64; 2]> {
        let mut offset = if self.hops == 0 {
            0
        } else {
            OVERLAP + self.pending.len()
        };
        let mut output = Vec::with_capacity(len);
        for x in self.pending.drain(..len.min(self.pending.len())) {
            output.push(x.map(f64::from_bits));
        }
        if output.len() == len {
            return output;
        }
        self.bins.resize(BINS, Bin::default());
        self.input.resize(N, [0; 2]);
        self.sum.resize(N, [0; 2]);
        WORK.with_borrow_mut(|work| {
            while output.len() < len {
                self.input.copy_within(HOP.., 0);
                for x in &mut self.input[OVERLAP..] {
                    *x = read(offset).map(f64::to_bits);
                    offset += 1;
                }
                self.transform(work, strength, floor);
                self.hops += 1;
                if self.hops > OVERLAP / HOP {
                    for &x in &self.sum[..HOP] {
                        if output.len() < len {
                            output.push(x.map(f64::from_bits));
                        } else {
                            self.pending.push(x);
                        }
                    }
                }
                self.sum.copy_within(HOP.., 0);
                self.sum[OVERLAP..].fill([0; 2]);
            }
        });
        output
    }

    fn transform(&mut self, work: &mut Workspace, strength: f64, floor: f64) {
        let Plans {
            forward,
            inverse,
            window,
            scale: full_scale,
        } = &*PLANS;

        let Workspace {
            time,
            scratch,
            channels,
        } = work;
        // Only an entirely empty analysis window is a zero transform.
        // Still drain the preceding overlap and advance both clocks.
        if self.input.iter().all(|&pair| pair == [0; 2]) {
            self.active = 0;
            return;
        }
        // Mono sources are expanded to stereo at import. A shared
        // transform is exact only when the *entire* support agrees.
        let mono = self.input.iter().all(|p| p[0] == p[1]);
        let count = if mono { 1 } else { 2 };
        for (c, data) in channels[..count].iter_mut().enumerate() {
            for (i, v) in time.iter_mut().enumerate() {
                *v = Complex64::new(f64::from_bits(self.input[i][c]) * window[i], 0.);
            }
            forward.process_outofplace_with_scratch(time, data, scratch);
        }
        let lead = if self.active < 3 {
            self.input
                .iter()
                .take_while(|pair| pair.iter().all(|&x| f64::from_bits(x).abs() < 1e-15))
                .count()
        } else {
            0
        };
        // Normalize by the window support since actual signal entry,
        // not the global hop clock (which includes any digital silence).
        let scale = if lead == 0 {
            *full_scale
        } else {
            scale(&window[lead.min(OVERLAP)..])
        };
        let power: [f64; BINS] = std::array::from_fn(|k| {
            scale * (channels[0][k].norm_sqr() + channels[count - 1][k].norm_sqr())
        });
        let gains = self.mask(&power, lead, floor);
        // One smoothed mask serves both channels and both mirror bins.
        let mask: [f64; BINS] = std::array::from_fn(|k| {
            let gain = gains[k].max(smooth(&gains, k));
            1. - strength * (1. - gain)
        });
        for (c, data) in channels[..count].iter_mut().enumerate() {
            for (i, v) in data.iter_mut().enumerate() {
                *v *= mask[i.min(N - i)];
            }
            inverse.process_outofplace_with_scratch(data, time, scratch);
            for (i, v) in time.iter().enumerate() {
                let add = v.re * window[i] / N as f64;
                let pair = &mut self.sum[i];
                pair[c] = (f64::from_bits(pair[c]) + add).to_bits();
                if mono {
                    pair[1] = (f64::from_bits(pair[1]) + add).to_bits();
                }
            }
        }
    }

    fn mask(&mut self, power: &[f64; BINS], lead: usize, floor: f64) -> [f64; BINS] {
        let total = power.iter().sum::<f64>();
        if total < EPS {
            self.active = 0;
            return [1.; BINS];
        }
        if self.active == 0 {
            // Bootstrap only on diffuse audio. A partial hop, isolated
            // transient or tonal attack is not a noise profile. Flatness is
            // geometric/arithmetical mean power; use crest for flat impulses.
            let mean = total / BINS as f64;
            let flatness =
                (power.iter().map(|&p| p.max(EPS).ln()).sum::<f64>() / BINS as f64).exp() / mean;
            let mut peak = 0f64;
            let mut energy = 0.;
            for pair in &self.input[lead..] {
                let p = pair.iter().map(|&v| f64::from_bits(v).powi(2)).sum::<f64>();
                peak = peak.max(p);
                energy += p;
            }
            if lead > OVERLAP || flatness < 0.12 || peak * (N - lead) as f64 > 64. * energy {
                return [1.; BINS];
            }
            self.bins.fill(Bin::default());
        }
        let age = self.active;
        self.active += 1;
        // Two zero guard cells avoid rechecking both edges for each bin.
        let mut quiet = [(0., 0u8); BINS + 2];
        for (k, b) in self.bins.iter_mut().enumerate() {
            if b.first.update(smooth(power, k), age) < 3. {
                quiet[k + 1] = (power[k], 1);
            }
        }
        let mut gains = [0.; BINS];
        for (k, b) in self.bins.iter_mut().enumerate() {
            let [left, center, right] = [quiet[k], quiet[k + 1], quiet[k + 2]];
            let count = left.1 + center.1 + right.1;
            let background = if count > 0 {
                (left.0 + center.0 + right.0) / f64::from(count)
            } else {
                smooth(power, k)
            };
            gains[k] = b.gain(power[k], background, age, floor);
        }
        gains
    }
}

fn smooth(values: &[f64; BINS], k: usize) -> f64 {
    0.25 * (values[k.saturating_sub(1)] + 2. * values[k] + values[(k + 1).min(BINS - 1)])
}
