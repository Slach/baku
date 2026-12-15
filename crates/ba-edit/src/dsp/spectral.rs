//! Stereo-linked log-spectral amplitude estimator. The input clock leads the
//! presentation clock by the overlap plus the unconsumed portion of a hop.
//! Both clocks advance only in integer samples, even for non-hop-sized reads.
use rustfft::{Fft, FftDirection, algorithm::Radix4, num_complex::Complex64};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

const N: usize = 2048;
const HOP: usize = N / 4;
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
        let age = if f64::from_bits(self.smoothed) < EPS {
            0
        } else {
            age
        };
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
        for i in 1..=10 {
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
        let forward = Radix4::new(N, FftDirection::Forward);
        let inverse = Radix4::new(N, FftDirection::Inverse);
        let mut scratch = vec![
            Complex64::default();
            forward
                .get_inplace_scratch_len()
                .max(inverse.get_inplace_scratch_len())
        ];
        let window: Vec<_> = (0..N)
            .map(|i| ((i as f64 + 0.5) * PI / N as f64).sin() * std::f64::consts::FRAC_1_SQRT_2)
            .collect();
        let mut channels = [vec![Complex64::default(); N], vec![Complex64::default(); N]];
        while output.len() < len {
            self.input.copy_within(HOP.., 0);
            for x in &mut self.input[OVERLAP..] {
                *x = read(offset).map(f64::to_bits);
                offset += 1;
            }
            for (c, data) in channels.iter_mut().enumerate() {
                for (i, v) in data.iter_mut().enumerate() {
                    *v = Complex64::new(f64::from_bits(self.input[i][c]) * window[i], 0.);
                }
                forward.process_with_scratch(data, &mut scratch);
            }
            // Correct startup power for zero extension at the left edge.
            let scale = 0.5 * (N as f64 / 4.)
                / window[N.saturating_sub(offset)..]
                    .iter()
                    .map(|w| w * w)
                    .sum::<f64>();
            let power: [f64; BINS] = std::array::from_fn(|k| {
                scale * (channels[0][k].norm_sqr() + channels[1][k].norm_sqr())
            });
            let mut quiet = [false; BINS];
            for (k, b) in self.bins.iter_mut().enumerate() {
                quiet[k] = b.first.update(smooth(&power, k), self.hops) < 3.;
            }
            let mut gains = [0.; BINS];
            for (k, b) in self.bins.iter_mut().enumerate() {
                let (mut sum, mut count) = (0., 0.);
                for j in k.saturating_sub(1)..=(k + 1).min(BINS - 1) {
                    if quiet[j] {
                        sum += power[j];
                        count += 1.;
                    }
                }
                let background = if count > 0. {
                    sum / count
                } else {
                    smooth(&power, k)
                };
                gains[k] = b.gain(power[k], background, self.hops, floor);
            }
            for (c, data) in channels.iter_mut().enumerate() {
                for (i, v) in data.iter_mut().enumerate() {
                    let k = i.min(N - i);
                    let gain = gains[k].max(smooth(&gains, k));
                    *v *= 1. - strength * (1. - gain);
                }
                inverse.process_with_scratch(data, &mut scratch);
                for (i, v) in data.iter().enumerate() {
                    let sum = &mut self.sum[i][c];
                    *sum = (f64::from_bits(*sum) + v.re * window[i] / N as f64).to_bits();
                }
            }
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
        output
    }
}

fn smooth(values: &[f64; BINS], k: usize) -> f64 {
    0.25 * (values[k.saturating_sub(1)] + 2. * values[k] + values[(k + 1).min(BINS - 1)])
}
