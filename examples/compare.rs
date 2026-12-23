//! Developer tool: `compare REFERENCE.f32 TEXT` renders TEXT with Michael, writes
//! `target/compare.f32`, and prints how close it is to onnxruntime's output.
use hummingbird::engine::{Engine, Style, Voice};
use hummingbird::text::Pauses;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let reference: Vec<f32> = std::fs::read(args.next().expect("reference file"))
        .unwrap()
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    let text = args.next().expect("text");
    let t = Instant::now();
    let engine = Engine::new(Style::default()).unwrap();
    println!("load {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    for _ in 0..3 {
        let t = Instant::now();
        let mut first = None;
        let mut n = 0;
        engine
            .speak(&text, Voice::Michael, Pauses::default(), &mut |s| {
                first.get_or_insert_with(|| t.elapsed().as_secs_f64() * 1e3);
                n += s.len();
                true
            })
            .unwrap();
        println!(
            "first sound {:.1} ms, {:.1}x real time",
            first.unwrap(),
            n as f64 / 24000.0 / t.elapsed().as_secs_f64()
        );
    }
    let ours = engine.render(&text, Voice::Michael).unwrap();
    std::fs::write(
        "target/compare.f32",
        ours.iter().flat_map(|s| s.to_le_bytes()).collect::<Vec<_>>(),
    )
    .unwrap();
    let n = ours.len().min(reference.len());
    let signal: f64 = reference.iter().map(|s| (*s as f64).powi(2)).sum();
    let noise: f64 = (0..n)
        .map(|i| (ours[i] as f64 - reference[i] as f64).powi(2))
        .sum();
    let max = (0..n).map(|i| (ours[i] - reference[i]).abs()).fold(0.0, f32::max);
    println!(
        "samples {} vs {}, max difference {max:.6}, signal to difference {:.1} dB",
        ours.len(),
        reference.len(),
        10.0 * (signal / noise).log10()
    );
}
