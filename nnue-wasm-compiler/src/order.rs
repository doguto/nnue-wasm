// The sparse affine skips blocks of four zero inputs. Units that are active in the same positions share a block.
use crate::network::Network;
use crate::spec::{LayerKind, Spec};

const BLOCK: usize = 4;
const MAX_SWEEPS: usize = 20;

#[derive(Debug)]
pub struct Order {
    pub units: Vec<usize>, // [new index] -> original index, for one perspective
    pub before: f64,
    pub after: f64,
}

// One perspective of a position per line: the indices of the active features.
pub fn parse_samples(text: &str, spec: &Spec) -> Result<Vec<Vec<usize>>, String> {
    let sample = |(index, line): (usize, &str)| {
        let feature = |word: &str| {
            let feature = word.parse().ok().filter(|f| *f < spec.features);
            feature.ok_or_else(|| format!("{}: invalid feature {word}", index + 1))
        };
        line.split_whitespace().map(feature).collect()
    };
    let samples: Vec<Vec<usize>> = text.lines().enumerate().map(sample).collect::<Result<_, _>>()?;
    if samples.is_empty() {
        return Err(" no samples".into());
    }
    Ok(samples)
}

pub fn order(spec: &Spec, net: &Network, samples: &[Vec<usize>]) -> Order {
    let activity = activity(spec, net, samples);
    let original: Vec<usize> = (0..activity.len()).collect();
    let mut units = group(&activity);
    improve(&mut units, &activity);
    let total = (samples.len() * activity.len() / BLOCK) as f64;
    let rate = |units: &[usize]| nonzero_blocks(units, &activity) as f64 / total;
    Order { before: rate(&original), after: rate(&units), units }
}

type Bits = Vec<u64>; // one bit per sample

fn activity(spec: &Spec, net: &Network, samples: &[Vec<usize>]) -> Vec<Bits> {
    let half = spec.layers[1].inputs / 2;
    let mut activity = vec![vec![0; samples.len().div_ceil(64)]; half];
    for (s, sample) in samples.iter().enumerate() {
        let mut values: Vec<i32> = net.ft_biases.iter().map(|b| *b as i32).collect();
        for feature in sample {
            let column = &net.ft_weights[feature * spec.width..][..spec.width];
            values.iter_mut().zip(column).for_each(|(v, w)| *v += *w as i32);
        }
        for (k, bits) in activity.iter_mut().enumerate() {
            let active = match spec.layers[0].kind {
                LayerKind::PairwiseMul { clamp, shift } => {
                    (values[k].clamp(0, clamp) * values[k + half].clamp(0, clamp)) >> shift > 0
                }
                LayerKind::Clip { shift } => values[k] >> shift > 0,
                LayerKind::FirstSqrClip { clamp, shift } => values[k].clamp(0, clamp).pow(2) >> shift > 0,
                _ => unreachable!("rejected by the parser"),
            };
            bits[s / 64] |= (active as u64) << (s % 64);
        }
    }
    activity
}

fn count(bits: impl Iterator<Item = u64>) -> u32 {
    bits.map(u64::count_ones).sum()
}

fn union<'a>(units: impl Iterator<Item = &'a usize>, activity: &[Bits]) -> Bits {
    let mut all = vec![0; activity[0].len()];
    for unit in units {
        all.iter_mut().zip(&activity[*unit]).for_each(|(a, b)| *a |= b);
    }
    all
}

fn nonzero_blocks(units: &[usize], activity: &[Bits]) -> u32 {
    units.chunks(BLOCK).map(|block| count(union(block.iter(), activity).into_iter())).sum()
}

// Starts each block with the most active unit left, then adds the units that are rarely active without it.
fn group(activity: &[Bits]) -> Vec<usize> {
    let active: Vec<u32> = activity.iter().map(|bits| count(bits.iter().copied())).collect();
    let mut left: Vec<usize> = (0..activity.len()).collect();
    left.sort_by_key(|unit| std::cmp::Reverse(active[*unit]));
    let mut units = Vec::with_capacity(left.len());
    while !left.is_empty() {
        let first = units.len();
        units.push(left.remove(0));
        for _ in 1..BLOCK {
            let block = union(units[first..].iter(), activity);
            let cost = |unit: usize| {
                let alone = count(activity[unit].iter().zip(&block).map(|(a, b)| a & !b));
                2 * alone as i64 - active[unit] as i64
            };
            let best = (0..left.len()).min_by_key(|i| cost(left[*i])).expect("the width is a multiple of the block");
            units.push(left.remove(best));
        }
    }
    units
}

// Swaps units between blocks while that lowers the number of nonzero blocks.
fn improve(units: &mut [usize], activity: &[Bits]) {
    let rest = |units: &[usize], i: usize| {
        let block = i / BLOCK * BLOCK;
        union((block..block + BLOCK).filter(|k| *k != i).map(|k| &units[k]), activity)
    };
    let with = |rest: &Bits, unit: usize| count(rest.iter().zip(&activity[unit]).map(|(a, b)| a | b));
    let mut rests: Vec<Bits> = (0..units.len()).map(|i| rest(units, i)).collect();
    for _ in 0..MAX_SWEEPS {
        let mut improved = false;
        for i in 0..units.len() {
            for j in (i / BLOCK + 1) * BLOCK..units.len() {
                let now = with(&rests[i], units[i]) + with(&rests[j], units[j]);
                if with(&rests[i], units[j]) + with(&rests[j], units[i]) < now {
                    units.swap(i, j);
                    for start in [i / BLOCK * BLOCK, j / BLOCK * BLOCK] {
                        (start..start + BLOCK).for_each(|k| rests[k] = rest(units, k));
                    }
                    improved = true;
                }
            }
        }
        if !improved {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_units_that_are_active_together() {
        // Unit u is active only in sample u % 8.
        let activity: Vec<Bits> = (0..32).map(|u| vec![1 << (u % 8)]).collect();
        let mut units = group(&activity);
        improve(&mut units, &activity);
        assert_eq!(nonzero_blocks(&units, &activity), 8);
        units.sort_unstable();
        assert_eq!(units, (0..32).collect::<Vec<_>>());
    }

    #[test]
    fn swaps_lower_the_number_of_nonzero_blocks() {
        let activity: Vec<Bits> = (0..32).map(|u| vec![1 << (u % 8)]).collect();
        let mut units: Vec<usize> = (0..32).collect();
        assert_eq!(nonzero_blocks(&units, &activity), 32);
        improve(&mut units, &activity);
        assert!(nonzero_blocks(&units, &activity) < 32);
    }

    #[test]
    fn rejects_invalid_samples() {
        let spec = Spec { features: 10, ..Spec::default() };
        assert_eq!(parse_samples("1 2\n9\n", &spec).unwrap(), [vec![1, 2], vec![9]]);
        assert!(parse_samples("1\n10\n", &spec).unwrap_err().starts_with("2:"));
        assert!(parse_samples("", &spec).is_err());
    }
}
