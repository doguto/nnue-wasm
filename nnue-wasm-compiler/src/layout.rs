use crate::network::Network;
use crate::spec::{LayerKind, Spec};

// The first affine layer skips blocks of this many inputs when all of them are zero.
const BLOCK: usize = 4;

// Positions as lines of active feature indices.
pub fn parse_profile(text: &str, spec: &Spec) -> Result<Vec<Vec<usize>>, String> {
    let mut samples = Vec::new();
    for (i, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let features: Option<Vec<usize>> =
            line.split_whitespace().map(|x| x.parse().ok().filter(|f| *f < spec.features)).collect();
        samples.push(features.ok_or_else(|| format!("{}: invalid feature index", i + 1))?);
    }
    if samples.is_empty() {
        return Err("no positions".into());
    }
    Ok(samples)
}

pub struct Layout {
    // order[slot] is the output of the first layer stored there. Both perspectives use the same order.
    pub order: Vec<usize>,
    pub density_before: f64,
    pub density_after: f64,
}

type Bits = Vec<u64>;

// Groups the outputs that are nonzero in the same positions, so that more blocks are entirely zero.
pub fn optimize(spec: &Spec, net: &Network, samples: &[Vec<usize>]) -> Layout {
    let active = nonzero_outputs(spec, net, samples);
    let density = |order: &[usize]| {
        let blocks = order.chunks(BLOCK).map(|block| {
            let mut union = vec![0; active[0].len()];
            block.iter().for_each(|output| merge(&mut union, &active[*output]));
            count(&union)
        });
        blocks.sum::<u32>() as f64 / (samples.len() * order.len().div_ceil(BLOCK)) as f64
    };

    let identity: Vec<usize> = (0..active.len()).collect();
    let mut left = identity.clone();
    left.sort_by_key(|output| count(&active[*output]));
    let mut order = Vec::with_capacity(left.len());
    while let Some(seed) = left.pop() {
        let mut union = active[seed].clone();
        order.push(seed);
        for _ in 1..BLOCK.min(left.len() + 1) {
            let score = |output: usize| {
                let shared: u32 = active[output].iter().zip(&union).map(|(a, b)| (a & b).count_ones()).sum();
                (shared, std::cmp::Reverse(count(&active[output])))
            };
            let best = (0..left.len()).max_by_key(|i| score(left[*i])).unwrap();
            let output = left.remove(best);
            merge(&mut union, &active[output]);
            order.push(output);
        }
    }
    Layout { density_before: density(&identity), density_after: density(&order), order }
}

fn nonzero_outputs(spec: &Spec, net: &Network, samples: &[Vec<usize>]) -> Vec<Bits> {
    let outputs = spec.layers[0].outputs / 2;
    let mut active = vec![vec![0u64; samples.len().div_ceil(64)]; outputs];
    for (i, features) in samples.iter().enumerate() {
        let mut values: Vec<i32> = net.ft_biases.iter().map(|b| *b as i32).collect();
        for feature in features {
            let row = &net.ft_weights[feature * spec.width..][..spec.width];
            values.iter_mut().zip(row).for_each(|(value, weight)| *value += *weight as i32);
        }
        for (output, bits) in active.iter_mut().enumerate() {
            let nonzero = match spec.layers[0].kind {
                LayerKind::PairwiseMul { clamp, shift } => {
                    (values[output].clamp(0, clamp) * values[output + outputs].clamp(0, clamp)) >> shift > 0
                }
                LayerKind::Clip { shift } => values[output] >> shift > 0,
                _ => unreachable!("rejected by the parser"),
            };
            bits[i / 64] |= (nonzero as u64) << (i % 64);
        }
    }
    active
}

fn merge(union: &mut Bits, bits: &Bits) {
    union.iter_mut().zip(bits).for_each(|(a, b)| *a |= b);
}

fn count(bits: &Bits) -> u32 {
    bits.iter().map(|b| b.count_ones()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = "network n\nfeatures 2 active 1\ntransformer 128\npairwise_mul clamp 127 shift 7\naffine 1\n";

    // Feature 0 activates the even outputs and feature 1 the odd ones.
    fn network() -> Network {
        let weight = |i: usize| if (i % 64) % 2 == i / 128 { 100 } else { 0 };
        Network { ft_biases: vec![0; 128], ft_weights: (0..256).map(weight).collect() }
    }

    #[test]
    fn groups_outputs_that_are_nonzero_together() {
        let spec = Spec::parse(SPEC).unwrap();
        let samples = parse_profile("0\n1\n", &spec).unwrap();
        let layout = optimize(&spec, &network(), &samples);
        assert_eq!((layout.density_before, layout.density_after), (1.0, 0.5));
        let mut order = layout.order;
        order.sort_unstable();
        assert_eq!(order, (0..64).collect::<Vec<_>>());
    }

    #[test]
    fn rejects_invalid_profiles() {
        let spec = Spec::parse(SPEC).unwrap();
        assert!(parse_profile("", &spec).is_err());
        assert!(parse_profile("0\n2\n", &spec).unwrap_err().starts_with("2:"));
    }
}
