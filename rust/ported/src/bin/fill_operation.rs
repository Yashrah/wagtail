//! `fill_operation construct|run`: reads `{"args": [...], "kwargs": {...}}`
//! lines on stdin and prints one result line per input. See `ported::harness`.

use std::io::{self, BufRead, Write};

fn main() -> io::Result<()> {
    let function = std::env::args().nth(1).unwrap_or_default();
    if function != "construct" && function != "run" {
        eprintln!("usage: fill_operation construct|run < input.jsonl");
        std::process::exit(2);
    }
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        writeln!(stdout, "{}", ported::harness::handle_line(&function, &line))?;
    }
    Ok(())
}
