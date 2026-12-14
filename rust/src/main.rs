//! Runs the port over the oracle cases, following the contract in
//! apps/discovery/engine/verify.py:
//!
//!     fill-geometry <cases.jsonl> <actual.jsonl> <runs>

use std::env;
use std::fs::{self, File};
use std::hint::black_box;
use std::io::{BufWriter, Write};
use std::process::exit;
use std::time::Instant;

use fill_geometry::{fill_geometry, Case, Error, FillOperation, Rendition};

/// The number after `"key": ` at or after `from`, and the position after it.
/// None when the value is null.
fn field(line: &str, key: &str, from: usize) -> (Option<f64>, usize) {
    let needle = format!("\"{key}\": ");
    let start = from + line[from..].find(&needle).expect("missing key") + needle.len();
    let rest = &line[start..];
    if rest.starts_with("null") {
        return (None, start + 4);
    }
    let len = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '-' || c == '.' || c == 'e' || c == 'E' || c == '+'))
        .unwrap_or(rest.len());
    (Some(rest[..len].parse().expect("not a number")), start + len)
}

fn parse_case(line: &str) -> Case {
    let (id, _) = field(line, "id", 0);
    let image_at = line.find("\"image\": ").expect("missing image");
    let (image_width, at) = field(line, "width", image_at);
    let (image_height, _) = field(line, "height", at);
    let focal_at = line.find("\"focal\": ").expect("missing focal");
    let focal = if line[focal_at..].starts_with("\"focal\": null") {
        None
    } else {
        let (x, at) = field(line, "x", focal_at);
        let (y, at) = field(line, "y", at);
        let (width, at) = field(line, "width", at);
        let (height, _) = field(line, "height", at);
        Some((x.unwrap(), y.unwrap(), width.unwrap(), height.unwrap()))
    };
    let target_at = line.find("\"target\": ").expect("missing target");
    let (width, at) = field(line, "width", target_at);
    let (height, at) = field(line, "height", at);
    let (closeness, _) = field(line, "closeness", at);
    Case {
        id: id.unwrap() as u64,
        image: (image_width.unwrap(), image_height.unwrap()),
        focal,
        operation: FillOperation::new(width.unwrap(), height.unwrap(), closeness),
    }
}

fn write_result(out: &mut impl Write, id: u64, result: &Result<Rendition, Error>) -> std::io::Result<()> {
    match result {
        Err(error) => writeln!(out, "{{\"id\": {id}, \"error\": \"{error:?}\"}}"),
        Ok(r) => {
            let t = &r.transform;
            write!(
                out,
                "{{\"id\": {id}, \"crop\": [{}, {}, {}, {}], \"size\": [{}, {}], \"scale\": [{:?}, {:?}], \"offset\": [{:?}, {:?}], \"focal\": ",
                r.crop.left as i64, r.crop.top as i64, r.crop.right as i64, r.crop.bottom as i64,
                t.size.0 as i64, t.size.1 as i64,
                t.scale.0, t.scale.1, t.offset.0, t.offset.1,
            )?;
            match &r.focal {
                None => writeln!(out, "null}}"),
                Some(f) => writeln!(out, "[{:?}, {:?}, {:?}, {:?}]}}", f.left, f.top, f.right, f.bottom),
            }
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() != 4 {
        eprintln!("usage: fill-geometry <cases.jsonl> <actual.jsonl> <runs>");
        exit(2);
    }
    let runs: usize = args[3].parse().expect("runs must be a number");
    let text = fs::read_to_string(&args[1]).expect("cannot read cases");
    let cases: Vec<Case> = text.lines().filter(|l| !l.is_empty()).map(parse_case).collect();
    drop(text);

    let mut loop_ns = Vec::with_capacity(runs);
    let mut results: Vec<Result<Rendition, Error>> = Vec::new();
    for _ in 0..runs {
        // Like the Python loop, each run appends to an empty list.
        let mut run_results = Vec::new();
        let start = Instant::now();
        for case in black_box(&cases) {
            run_results.push(fill_geometry(case));
        }
        let elapsed = start.elapsed().as_nanos();
        black_box(&run_results);
        loop_ns.push(elapsed);
        results = run_results;
    }

    let mut out = BufWriter::new(File::create(&args[2]).expect("cannot create output"));
    for (case, result) in cases.iter().zip(&results) {
        write_result(&mut out, case.id, result).expect("cannot write output");
    }
    out.flush().expect("cannot write output");

    let times: Vec<String> = loop_ns.iter().map(|n| n.to_string()).collect();
    println!("{{\"loopNs\": [{}]}}", times.join(", "));
}
