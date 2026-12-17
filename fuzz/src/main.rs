//! Standalone CLI runner for Filmic's `LibAFL` + Nautilus fuzzing campaigns.

use std::env;
use std::process::ExitCode;

use filmic_fuzz::{FuzzTarget, run_target_campaign};

const DEFAULT_ITERATIONS: usize = 250;
const DEFAULT_SEED: u64 = 0x0F11_0C65_2026_u64;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut target_arg = String::from("all");
    let mut iterations = DEFAULT_ITERATIONS;
    let mut seed = DEFAULT_SEED;

    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--target" if idx + 1 < args.len() => {
                target_arg.clone_from(&args[idx + 1]);
                idx += 2;
            }
            "--iters" if idx + 1 < args.len() => {
                if let Ok(parsed) = args[idx + 1].parse::<usize>() {
                    iterations = parsed.max(1);
                } else {
                    eprintln!("invalid --iters value: {}", args[idx + 1]);
                    return ExitCode::FAILURE;
                }
                idx += 2;
            }
            "--seed" if idx + 1 < args.len() => {
                if let Ok(parsed) = args[idx + 1].parse::<u64>() {
                    seed = parsed;
                } else {
                    eprintln!("invalid --seed value: {}", args[idx + 1]);
                    return ExitCode::FAILURE;
                }
                idx += 2;
            }
            "--help" | "-h" => {
                println!(
                    "usage: filmic-fuzz [--target all|cube|xmp|dng|meta|codecs] [--iters N] [--seed U64]"
                );
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("unknown argument: {other}");
                return ExitCode::FAILURE;
            }
        }
    }

    let targets: Vec<FuzzTarget> = if target_arg == "all" {
        FuzzTarget::ALL.to_vec()
    } else if let Some(single) = FuzzTarget::from_cli_name(&target_arg) {
        vec![single]
    } else {
        eprintln!("unknown target `{target_arg}` (expected: all|cube|xmp|dng|meta|codecs)");
        return ExitCode::FAILURE;
    };

    for (offset, target) in targets.into_iter().enumerate() {
        let target_seed = seed.wrapping_add(u64::try_from(offset).unwrap_or(0));
        match run_target_campaign(target, target_seed, iterations) {
            Ok(stats) => {
                println!(
                    "filmic-fuzz [{}]: {} executions OK",
                    stats.target, stats.executions
                );
            }
            Err(err) => {
                eprintln!("filmic-fuzz [{target}] failed: {err}");
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}
