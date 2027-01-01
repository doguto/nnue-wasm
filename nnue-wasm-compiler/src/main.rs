mod analysis;
mod emit;
mod ir;
mod network;
mod order;
mod select;
mod spec;

use std::process::ExitCode;

use analysis::Facts;
use emit::{FtWeights, Output};
use ir::Cpu;
use network::Network;
use select::{Options, Target};
use spec::Spec;

const USAGE: &str = "\
usage: nnue-wasm-compiler <spec> -o <header> [--net nn.bin [--samples file]] [--target relaxed|simd128|scalar]
                          [--cpu both|x64|arm64] [--ft-weights auto|i8|i16] [--namespace name]
                          [--force candidate]";

fn choice<T: Copy>(flag: &str, value: &str, allowed: &[(&str, T)]) -> Result<T, String> {
    let found = allowed.iter().find(|(name, _)| *name == value);
    found.map(|(_, v)| *v).ok_or_else(|| format!("invalid value for {flag}: {value}"))
}

fn run() -> Result<(), String> {
    let (mut spec_path, mut output, mut net_path, mut samples_path, mut namespace) = (None, None, None, None, None);
    let mut options = Options { target: Target::Relaxed, cpu: Cpu::Both, force: None };
    let mut ft_weights = FtWeights::Auto;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if !argument.starts_with('-') {
            spec_path = Some(argument);
            continue;
        }
        let flag = argument.as_str();
        let value = arguments.next().ok_or_else(|| format!("missing value for {flag}"))?;
        match flag {
            "-o" => output = Some(value),
            "--net" => net_path = Some(value),
            "--samples" => samples_path = Some(value),
            "--namespace" => namespace = Some(value),
            "--force" => options.force = Some(value),
            "--target" => {
                let targets = [("relaxed", Target::Relaxed), ("simd128", Target::Simd128), ("scalar", Target::Scalar)];
                options.target = choice(flag, &value, &targets)?;
            }
            "--cpu" => {
                options.cpu = choice(flag, &value, &[("both", Cpu::Both), ("x64", Cpu::X64), ("arm64", Cpu::Arm64)])?
            }
            "--ft-weights" => {
                let formats = [("auto", FtWeights::Auto), ("i8", FtWeights::I8), ("i16", FtWeights::I16)];
                ft_weights = choice(flag, &value, &formats)?;
            }
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    let (Some(spec_path), Some(output)) = (spec_path, output) else { return Err(USAGE.into()) };
    if samples_path.is_some() && net_path.is_none() {
        return Err("--samples needs --net".into());
    }

    let text = std::fs::read_to_string(&spec_path).map_err(|e| format!("{spec_path}: {e}"))?;
    let spec = Spec::parse(&text).map_err(|e| format!("{spec_path}:{e}"))?;
    let (facts, order) = match &net_path {
        None => (Facts::default(), None),
        Some(path) => {
            let data = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
            let network = Network::parse(&data, &spec).map_err(|e| format!("{path}: {e}"))?;
            let facts = analysis::analyze(&spec, &network)?;
            eprintln!("accumulator: |x| <= {}", facts.accumulator_bound);
            eprintln!("weights outside 8 bits: {} of {}", facts.wide_weights, network.ft_weights.len());
            let order = match &samples_path {
                None => None,
                Some(path) => {
                    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
                    let samples = order::parse_samples(&text, &spec).map_err(|e| format!("{path}:{e}"))?;
                    let order = order::order(&spec, &network, &samples);
                    eprintln!("nonzero blocks: {:.1}% -> {:.1}%", 100.0 * order.before, 100.0 * order.after);
                    Some(order.units)
                }
            };
            (facts, order)
        }
    };
    let namespace = namespace.unwrap_or_else(|| spec.name.clone());
    let Output { header, report } = emit::emit(&spec, &facts, order, &options, ft_weights, &namespace)?;
    std::fs::write(&output, header).map_err(|e| format!("{output}: {e}"))?;
    eprint!("{report}");
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
