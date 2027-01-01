use crate::network::Network;
use crate::spec::Spec;

#[derive(Default)]
pub struct Facts {
    pub accumulator_bound: i32,
    pub wide_weights: usize,
    pub byte_weights: bool,
}

pub fn analyze(spec: &Spec, net: &Network) -> Facts {
    let wide_weights = net.ft_weights.iter().filter(|w| i8::try_from(**w).is_err()).count();
    let active = spec.active.min(spec.features);
    // No position may reach this bound. Beyond 16 bits the sums wrap around, as they do in the engines.
    let mut accumulator_bound = 0;
    let mut column = vec![0i32; spec.features];
    for unit in 0..spec.width {
        for (value, row) in column.iter_mut().zip(net.ft_weights.chunks_exact(spec.width)) {
            *value = (row[unit] as i32).abs();
        }
        column.select_nth_unstable_by(active - 1, |a, b| b.cmp(a));
        let bound = (net.ft_biases[unit] as i32).abs() + column[..active].iter().sum::<i32>();
        accumulator_bound = accumulator_bound.max(bound);
    }
    Facts { accumulator_bound, wide_weights, byte_weights: wide_weights * 100 < net.ft_weights.len() }
}
