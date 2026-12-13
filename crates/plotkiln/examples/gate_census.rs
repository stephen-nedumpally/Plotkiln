//! Runs the native gate (no drawing) over figure files and counts the
//! reasons it turns figures away.
//!
//! Usage: cargo run --release -p plotkiln --example gate_census -- DIR_OR_FILE... [--tsv OUT]
//!
//! Prints one summary table: how many figures are eligible and, for the
//! rest, the count per reason code with a few example details. With
//! `--tsv`, also writes one line per figure: file, `ok` or the reason, and
//! the detail.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use plotkiln::{native_eligibility, Error, RenderOptions};

fn collect(p: &Path, out: &mut Vec<PathBuf>) {
    if p.is_dir() {
        let mut entries: Vec<_> = std::fs::read_dir(p)
            .expect("read dir")
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        entries.sort();
        for e in entries {
            collect(&e, out);
        }
    } else if p.extension().is_some_and(|e| e == "json") {
        out.push(p.to_path_buf());
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let tsv = args.iter().position(|a| a == "--tsv").map(|i| {
        let out = args.get(i + 1).cloned().expect("--tsv needs a path");
        args.drain(i..=i + 1);
        out
    });
    let mut files = Vec::new();
    for a in &args {
        collect(Path::new(a), &mut files);
    }
    let opts = RenderOptions::default();
    let mut ok = 0usize;
    let mut reasons: BTreeMap<String, (usize, Vec<String>)> = BTreeMap::new();
    let mut lines = Vec::new();
    for f in &files {
        let text = match std::fs::read_to_string(f) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("{}: {e}", f.display());
                continue;
            }
        };
        let (code, detail) = match native_eligibility(&text, &opts) {
            Ok(_) => {
                ok += 1;
                ("ok".to_string(), String::new())
            }
            Err(Error::NotEligible { reason, detail }) => (reason.to_string(), detail),
            Err(e) => (format!("error:{}", e.kind()), e.to_string()),
        };
        if code != "ok" {
            let entry = reasons.entry(code.clone()).or_default();
            entry.0 += 1;
            if entry.1.len() < 4 && !entry.1.contains(&detail) {
                entry.1.push(detail.clone());
            }
        }
        lines.push(format!("{}\t{code}\t{detail}", f.display()));
    }
    let total = files.len();
    println!(
        "{ok} of {total} eligible ({:.1}%)",
        100.0 * ok as f64 / total.max(1) as f64
    );
    let mut sorted: Vec<_> = reasons.into_iter().collect();
    sorted.sort_by_key(|e| std::cmp::Reverse(e.1 .0));
    for (code, (n, examples)) in sorted {
        println!("{n:6}  {code:24}  e.g. {}", examples.join(" | "));
    }
    if let Some(path) = tsv {
        std::fs::write(&path, lines.join("\n") + "\n").expect("write tsv");
    }
}
