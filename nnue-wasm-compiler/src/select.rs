use std::array::from_fn;

use crate::ir::{Cpu, Inst::*, Kernel, Vector};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Relaxed,
    Simd128,
    Scalar,
}

pub struct Options {
    pub target: Target,
    pub cpu: Cpu,
    pub force: Option<String>,
}

#[derive(Debug)]
pub struct Selection {
    pub best: Kernel,
    pub candidates: Vec<Kernel>,
}

// (i16 a0, a1, b0, b1) -> u8: clamp(a, 0, clamp) * clamp(b, 0, clamp) >> shift
pub fn pairwise_mul(clamp: i32, shift: u32, options: &Options) -> Result<Selection, String> {
    let mut candidates = vec![Kernel::build("words", |k, [a0, a1, b0, b1]| {
        let (zero, top) = (k.add(Splat16(0)), k.add(Splat16(clamp as i16)));
        let [lo, hi] = [(a0, b0), (a1, b1)].map(|(a, b)| {
            let [a, b] = [a, b].map(|x| {
                let capped = k.add(MinS16(x, top));
                k.add(MaxS16(capped, zero))
            });
            let product = k.add(Mul16(a, b));
            k.add(ShrU16(product, shift))
        });
        k.add(NarrowI16U(lo, hi))
    })];

    // The remaining candidates use the saturation at 127 as the upper clamp.
    candidates.push(Kernel::build("signed_products", |k, [a0, a1, b0, b1]| {
        let narrowed = k.add(NarrowI16S(a0, a1));
        let zero = k.add(Splat8(0));
        let a = k.add(MaxS8(narrowed, zero));
        let b = k.add(NarrowI16S(b0, b1));
        let [lo, hi] = [ExtMulLowS8(a, b), ExtMulHighS8(a, b)].map(|product| {
            let product = k.add(product);
            k.add(ShrS16(product, shift))
        });
        k.add(NarrowI16U(lo, hi))
    }));
    candidates.push(Kernel::build("high_bytes", |k, [a0, a1, b0, b1]| {
        let zero = k.add(Splat8(0));
        let [a, b] = [(a0, a1), (b0, b1)].map(|(x, y)| {
            let narrowed = k.add(NarrowI16S(x, y));
            k.add(MaxS8(narrowed, zero))
        });
        let doubled = k.add(Add8(a, a));
        let lo = k.add(ExtMulLowU8(doubled, b));
        let hi = k.add(ExtMulHighU8(doubled, b));
        k.add(OddBytes(lo, hi))
    }));
    if shift <= 8 {
        candidates.push(Kernel::build("even_odd", |k, [a0, a1, b0, b1]| {
            let (zero, low) = (k.add(Splat8(0)), k.add(Splat16(0xff)));
            let [a, b] = [(a0, a1), (b0, b1)].map(|(x, y)| {
                let narrowed = k.add(NarrowI16S(x, y));
                k.add(MaxS8(narrowed, zero))
            });
            let [a_even, b_even] = [a, b].map(|x| k.add(And(x, low)));
            let even = k.add(Mul16(a_even, b_even));
            let [a_odd, b_odd] = [a, b].map(|x| k.add(ShrU16(x, 8)));
            let odd = k.add(Mul16(a_odd, b_odd));
            let odd = k.add(Shl16(odd, 8 - shift));
            let odd = k.add(AndNot(odd, low));
            let even = k.add(ShrU16(even, shift));
            k.add(Or(even, odd))
        }));
        candidates.push(Kernel::build("relaxed_even_odd", |k, [a0, a1, b0, b1]| {
            let (zero, low) = (k.add(Splat8(0)), k.add(Splat16(0xff)));
            let [a, b] = [(a0, a1), (b0, b1)].map(|(x, y)| {
                let narrowed = k.add(NarrowI16S(x, y));
                k.add(MaxS8(narrowed, zero))
            });
            let a_even = k.add(And(a, low));
            let even = k.add(RelaxedDot16(b, a_even));
            let a_odd = k.add(AndNot(a, low));
            let odd = k.add(RelaxedDot16(b, a_odd));
            let odd = k.add(Shl16(odd, 8 - shift));
            let odd = k.add(AndNot(odd, low));
            let even = k.add(ShrU16(even, shift));
            k.add(Or(even, odd))
        }));
    }

    let inputs = samples(i16::MIN as i64, i16::MAX as i64, 2 * clamp as i64 + 4);
    let pairs: Vec<(i16, i16)> =
        inputs.iter().flat_map(|a| inputs.iter().map(move |b| (*a as i16, *b as i16))).collect();
    choose(candidates, options, |kernel| {
        pairs.chunks(16).all(|chunk| {
            let pair = |i: usize| chunk.get(i).copied().unwrap_or((0, 0));
            let (a, b): ([i16; 16], [i16; 16]) = (from_fn(|i| pair(i).0), from_fn(|i| pair(i).1));
            let expected =
                from_fn(|i| (((a[i] as i32).clamp(0, clamp) * (b[i] as i32).clamp(0, clamp)) >> shift) as u8);
            kernel.run(&[words(&a[..8]), words(&a[8..]), words(&b[..8]), words(&b[8..])]) == Some(expected)
        })
    })
}

// (i16 a0, a1) -> u8: clamp(a >> shift, 0, 127)
pub fn clip16(shift: u32, options: &Options) -> Result<Selection, String> {
    let kernel = Kernel::build("clip16", |k, inputs: [_; 2]| {
        let [a, b] = if shift > 0 { inputs.map(|x| k.add(ShrS16(x, shift))) } else { inputs };
        let narrowed = k.add(NarrowI16S(a, b));
        let zero = k.add(Splat8(0));
        k.add(MaxS8(narrowed, zero))
    });
    let inputs: Vec<i16> = (i16::MIN..=i16::MAX).collect();
    choose(vec![kernel], options, |kernel| {
        inputs.as_chunks::<16>().0.iter().all(|x| {
            let expected = from_fn(|i| (x[i] >> shift).clamp(0, 127) as u8);
            kernel.run(&[words(&x[..8]), words(&x[8..])]) == Some(expected)
        })
    })
}

// (i16 a0, a1) -> u8: clamp(a, 0, clamp)^2 >> shift
pub fn sqr_clip16(clamp: i32, shift: u32, options: &Options) -> Result<Selection, String> {
    let kernel = Kernel::build("sqr_clip16", |k, inputs: [_; 2]| {
        let (zero, top) = (k.add(Splat16(0)), k.add(Splat16(clamp as i16)));
        let [lo, hi] = inputs.map(|x| {
            let capped = k.add(MinS16(x, top));
            let x = k.add(MaxS16(capped, zero));
            let square = k.add(Mul16(x, x));
            k.add(ShrU16(square, shift))
        });
        k.add(NarrowI16U(lo, hi))
    });
    let inputs: Vec<i16> = (i16::MIN..=i16::MAX).collect();
    choose(vec![kernel], options, |kernel| {
        inputs.as_chunks::<16>().0.iter().all(|x| {
            let expected = from_fn(|i| ((x[i] as i32).clamp(0, clamp).pow(2) >> shift) as u8);
            kernel.run(&[words(&x[..8]), words(&x[8..])]) == Some(expected)
        })
    })
}

// (i32 a0, a1) -> i16 whose signed saturation to 8 bits is clamp(a >> shift, 0, 127)
pub fn clip32(shift: u32, options: &Options) -> Result<Selection, String> {
    let kernel = Kernel::build("clip32", |k, [a, b]| {
        let narrowed = k.add(NarrowI32U(a, b));
        k.add(ShrU16(narrowed, shift))
    });
    choose(vec![kernel], options, |kernel| matches_after_saturation(kernel, |x| (x >> shift).clamp(0, 127)))
}

// (i32 a0, a1) -> i16 whose signed saturation to 8 bits is min(a * a >> (2 * shift + 7), 127)
pub fn sqr32(shift: u32, options: &Options) -> Result<Selection, String> {
    let kernel = Kernel::build("sqr32", |k, [a, b]| {
        let x = k.add(NarrowI32S(a, b));
        let [lo, hi] = [ExtMulLowS16(x, x), ExtMulHighS16(x, x)].map(|square| {
            let square = k.add(square);
            k.add(ShrU32(square, 2 * shift + 7))
        });
        k.add(NarrowI32S(lo, hi))
    });
    choose(vec![kernel], options, |kernel| matches_after_saturation(kernel, |x| ((x * x) >> (2 * shift + 7)).min(127)))
}

// (i32 a0, a1) -> i16 whose signed saturation to 8 bits is clamp(a >> shift, 0, 127)^2 / 127
pub fn sqr_clip32(shift: u32, options: &Options) -> Result<Selection, String> {
    let kernel = Kernel::build("sqr_clip32", |k, [a, b]| {
        let (one, top) = (k.add(Splat16(1)), k.add(Splat16(127)));
        let narrowed = k.add(NarrowI32U(a, b));
        let shifted = k.add(ShrU16(narrowed, shift));
        let x = k.add(MinS16(shifted, top));
        let square = k.add(Mul16(x, x));
        let quotient = k.add(ShrU16(square, 7));
        let sum = k.add(Add16(square, quotient));
        let sum = k.add(Add16(sum, one));
        k.add(ShrU16(sum, 7))
    });
    choose(vec![kernel], options, |kernel| {
        matches_after_saturation(kernel, |x| (x >> shift).clamp(0, 127).pow(2) / 127)
    })
}

fn matches_after_saturation(kernel: &Kernel, expected: impl Fn(i64) -> i64) -> bool {
    samples(i32::MIN as i64, i32::MAX as i64, 70000).chunks(8).all(|chunk| {
        let x: [i64; 8] = from_fn(|i| chunk.get(i).copied().unwrap_or(0));
        let double = |from: usize| from_fn(|i| (x[from + i / 4] as i32).to_le_bytes()[i % 4]);
        kernel.run(&[double(0), double(4)]).is_some_and(|r| {
            (0..8).all(|i| i16::from_le_bytes([r[2 * i], r[2 * i + 1]]).clamp(-128, 127) as i64 == expected(x[i]))
        })
    })
}

fn choose(candidates: Vec<Kernel>, options: &Options, valid: impl Fn(&Kernel) -> bool) -> Result<Selection, String> {
    let mut candidates: Vec<Kernel> = candidates
        .into_iter()
        .filter(|k| (options.target == Target::Relaxed || !k.uses_relaxed()) && valid(k))
        .collect();
    candidates.sort_by_key(|k| (k.cost(options.cpu), k.cost(Cpu::Both)));
    let forced = candidates.iter().find(|k| Some(k.name) == options.force.as_deref());
    let best = forced.or(candidates.first()).ok_or("no valid lowering for this quantization")?.clone();
    Ok(Selection { best, candidates })
}

// Every value near zero, plus the neighbours of the powers of two and of the bounds.
fn samples(lo: i64, hi: i64, dense: i64) -> Vec<i64> {
    let powers = (0..32).flat_map(|n| [1i64 << n, -(1i64 << n)]).flat_map(|p| [p - 1, p, p + 1]);
    let mut values: Vec<i64> =
        (-dense..=dense).chain(powers).chain([lo, hi]).filter(|x| (lo..=hi).contains(x)).collect();
    values.sort_unstable();
    values.dedup();
    values
}

fn words(x: &[i16]) -> Vector {
    from_fn(|i| x[i / 2].to_le_bytes()[i % 2])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(clamp: i32, shift: u32, target: Target, cpu: Cpu) -> Vec<&'static str> {
        let options = Options { target, cpu, force: None };
        pairwise_mul(clamp, shift, &options).unwrap().candidates.iter().map(|k| k.name).collect()
    }

    #[test]
    fn keeps_only_correct_candidates() {
        assert_eq!(names(127, 7, Target::Relaxed, Cpu::Both).len(), 5);
        assert_eq!(names(254, 9, Target::Relaxed, Cpu::Both), ["words"]);
        assert!(!names(127, 7, Target::Simd128, Cpu::Both).contains(&"relaxed_even_odd"));
    }

    #[test]
    fn orders_by_the_cost_on_the_cpu() {
        assert_eq!(names(127, 7, Target::Relaxed, Cpu::X64)[0], "signed_products");
        assert_eq!(names(127, 7, Target::Relaxed, Cpu::Arm64)[0], "high_bytes");
    }

    #[test]
    fn reports_missing_lowerings() {
        let options = Options { target: Target::Relaxed, cpu: Cpu::Both, force: None };
        assert!(clip32(0, &options).is_err());
        assert!(clip32(6, &options).is_ok());
    }
}
