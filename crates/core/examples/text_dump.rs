//! 各レベルの譜面をテキスト描画して表示する: cargo run -p rhythm-core --example text_dump [level] [seed]
use rhythm_core::eval::evaluate;
use rhythm_core::generate::generate;
use rhythm_core::levels::levels;
use rhythm_core::render::text::{render, Class, TextMode, TextOptions};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let only: Option<u32> = args.get(1).and_then(|s| s.parse().ok());
    let seed: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    for l in levels() {
        if only.is_some_and(|o| o != l.id) {
            continue;
        }
        let s = generate(&l, seed);
        println!("== Lv{} {} ==", l.id, l.name);
        let p = s.onset_quarters();
        // 少しズレたタップを作る
        let taps: Vec<f64> = p.iter().enumerate().map(|(i, x)| 500.0 + 500.0 * x + [0.0, 30.0, -15.0, 70.0][i % 4]).collect();
        let r = evaluate(&p, &taps);
        for mode in [TextMode::Notation, TextMode::Grid] {
            for line in render(&s, &TextOptions { mode, max_width: 100, feedback: r.as_ref() }) {
                for seg in line {
                    let c = match seg.class {
                        Class::Plain => "0",
                        Class::Dim => "2",
                        Class::Accent => "36",
                        Class::Good => "32",
                        Class::Warn => "33",
                        Class::Bad => "31",
                    };
                    print!("\x1b[{c}m{}\x1b[0m", seg.text);
                }
                println!();
            }
            println!();
        }
    }
}
