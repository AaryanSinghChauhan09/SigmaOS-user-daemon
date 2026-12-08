#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-user-units — user unit inventory CLI.
//!
//! Usage: sigmaos-user-units list|enablement|non-enableable [dir]
//! Env SIGMAOS_HOME overrides $HOME for dir resolution.

use std::path::PathBuf;
use std::process::ExitCode;
use user_daemon as lib;

fn dirs() -> Vec<PathBuf> {
    let home = std::env::var("SIGMAOS_HOME")
        .map(PathBuf::from)
        .or_else(|_| std::env::var("HOME").map(PathBuf::from))
        .unwrap_or_else(|_| PathBuf::from("/"));
    lib::unit_dirs(&home)
}

fn collect() -> Vec<lib::Unit> {
    let mut out = Vec::new();
    for d in dirs() {
        out.extend(lib::scan_dir(&d));
    }
    out
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: sigmaos-user-units <list|enablement|non-enableable>");
        return ExitCode::from(2);
    }
    match args[1].as_str() {
        "list" => {
            let units = collect();
            for u in &units {
                let en = lib::is_enabled(&u.name).unwrap_or_else(|| "-".into());
                let ac = lib::is_active(&u.name).unwrap_or_else(|| "-".into());
                println!("{:<40} {:<12} {:<12} {}", u.name, en, ac, u.description);
            }
            println!("{} unit(s)", units.len());
            ExitCode::SUCCESS
        }
        "enablement" => {
            let units = collect();
            for (state, n) in lib::enablement_map(&units) {
                println!("{n:>4} {state}");
            }
            ExitCode::SUCCESS
        }
        "non-enableable" => {
            let units = collect();
            for u in lib::non_enableable(&units) {
                println!("{} (no WantedBy)", u.name);
            }
            println!("{} non-enableable", lib::non_enableable(&units).len());
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: sigmaos-user-units <list|enablement|non-enableable>");
            ExitCode::from(2)
        }
    }
}
