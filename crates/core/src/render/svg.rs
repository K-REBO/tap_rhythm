//! 1線のリズム譜を SVG で描く（web 版と共用する想定）。
//!
//! 符頭・旗・休符・拍子・付点・連符数字は SMuFL（Bravura）のグリフ、
//! 符幹・連桁・タイ・連符括弧・譜線・小節線はパスで描く。
//! SVG を表示する側で `font-family: Bravura` を使えるようにしておくこと。
//!
//! 座標の単位は譜線間隔 `SP`（SMuFL のフォントサイズ = 4 SP）。

use std::fmt::Write;

use crate::eval::EvalResult;
use crate::model::{to_quarters, Kind, Score};
use crate::render::text::{beam_groups, classify, tuplet_groups, Class};

/// 1 staff space（SVG ユーザ単位）
pub const SP: f64 = 10.0;

const NOTEHEAD_W: f64 = 1.18;
const STEM_W: f64 = 0.12;
const STEM_LEN: f64 = 3.5;
const BEAM_W: f64 = 0.5;
const BEAM_GAP: f64 = 0.75;
/// 1段の高さ（譜線から上 6.5、下 4.5）
const ABOVE: f64 = 6.5;
const BELOW: f64 = 6.0;
/// フィードバックのラベル行（譜線からの距離）
const LABEL_Y0: f64 = 3.0;
const LABEL_DY: f64 = 1.7;
const MARGIN: f64 = 1.5;

const INK: &str = "#1b1a17";
const PAPER: &str = "#fff";

fn color(c: Class) -> &'static str {
    match c {
        Class::Good => "#3f7a4a",
        Class::Warn => "#b07a1a",
        Class::Bad => "#c4391d",
        Class::Dim => "#999",
        _ => INK,
    }
}

#[derive(Clone, Debug)]
pub struct SvgOptions<'a> {
    /// 1段あたりの小節数
    pub measures_per_system: usize,
    pub feedback: Option<&'a EvalResult>,
    /// 背景を塗る
    pub background: bool,
}

struct MeasureGeom {
    system: usize,
    show_ts: bool,
    x_ts: f64,
    /// イベントの x（符頭の左端）
    xs: Vec<f64>,
    x_bar: f64,
    start_q: f64,
    starts_q: Vec<f64>,
    len_q: f64,
}

struct Geom {
    measures: Vec<MeasureGeom>,
    systems: usize,
    width: f64,
}

impl Geom {
    fn line_y(&self, system: usize) -> f64 {
        MARGIN + ABOVE + system as f64 * (ABOVE + BELOW)
    }

    fn height(&self) -> f64 {
        2.0 * MARGIN + self.systems as f64 * (ABOVE + BELOW)
    }

    /// 曲頭からの位置（四分音符単位）→ (段, x)。イベント間は線形補間
    fn x_of(&self, pos_q: f64) -> Option<(usize, f64)> {
        let mut mi = 0;
        for (i, g) in self.measures.iter().enumerate() {
            if pos_q >= g.start_q - 1e-9 {
                mi = i;
            }
        }
        self.x_in(mi, pos_q)
    }

    /// 小節 `mi` を基準に位置を x に換算する（小節外は外挿）
    fn x_in(&self, mi: usize, pos_q: f64) -> Option<(usize, f64)> {
        let m = self.measures.get(mi)?;
        let local = pos_q - m.start_q;
        let mut pts: Vec<(f64, f64)> = m.starts_q.iter().copied().zip(m.xs.iter().copied()).collect();
        pts.push((m.len_q, m.x_bar));
        if local <= pts[0].0 {
            // 小節頭より前: 1拍あたり次の区間と同じ比率で外挿
            let (q0, x0) = pts[0];
            let (q1, x1) = pts[1];
            return Some((m.system, x0 + (local - q0) * (x1 - x0) / (q1 - q0).max(1e-9)));
        }
        for w in pts.windows(2) {
            let ((q0, x0), (q1, x1)) = (w[0], w[1]);
            if local <= q1 {
                return Some((m.system, x0 + (local - q0) / (q1 - q0).max(1e-9) * (x1 - x0)));
            }
        }
        let (q0, x0) = pts[pts.len() - 2];
        let (q1, x1) = pts[pts.len() - 1];
        Some((m.system, x1 + (local - q1) * (x1 - x0) / (q1 - q0).max(1e-9)))
    }
}

fn event_width(dur_q: f64, dots: u8) -> f64 {
    2.2 + 3.5 * dur_q + 0.6 * dots as f64
}

fn ts_width(show: bool) -> f64 {
    if show { 2.6 } else { 0.0 }
}

fn layout(score: &Score, per_system: usize) -> Geom {
    let per = per_system.max(1);
    let n = score.measures.len();
    let systems = n.div_ceil(per).max(1);
    let mut prev_ts = None;
    // 各小節: (拍子表示, イベント幅)
    let natural: Vec<(bool, Vec<f64>)> = score
        .measures
        .iter()
        .map(|m| {
            let show = prev_ts != Some(&m.ts);
            prev_ts = Some(&m.ts);
            (show, m.events.iter().map(|e| event_width(to_quarters(e.duration()), e.dots)).collect())
        })
        .collect();
    let fixed = |show: bool| ts_width(show) + 1.2 + 0.6;
    let sys_natural: Vec<f64> = (0..systems)
        .map(|s| {
            natural[s * per..((s + 1) * per).min(n)]
                .iter()
                .map(|(show, ws)| fixed(*show) + ws.iter().sum::<f64>())
                .sum()
        })
        .collect();
    let content_w = sys_natural.iter().cloned().fold(0.0, f64::max);

    let mut measures = Vec::new();
    let mut start_q = 0.0;
    for s in 0..systems {
        let range = s * per..((s + 1) * per).min(n);
        let fixed_sum: f64 = natural[range.clone()].iter().map(|(show, _)| fixed(*show)).sum();
        let ev_sum: f64 = natural[range.clone()].iter().map(|(_, ws)| ws.iter().sum::<f64>()).sum();
        let k = if ev_sum > 0.0 { (content_w - fixed_sum) / ev_sum } else { 1.0 };
        let mut x = MARGIN;
        for mi in range {
            let (show, ws) = &natural[mi];
            let m = &score.measures[mi];
            let x_ts = x + 0.4;
            x += ts_width(*show) + 1.2;
            let mut xs = Vec::new();
            for w in ws {
                xs.push(x);
                x += w * k;
            }
            let x_bar = x;
            x += 0.6;
            let len_q = to_quarters(m.ts.len());
            measures.push(MeasureGeom {
                system: s,
                show_ts: *show,
                x_ts,
                xs,
                x_bar,
                start_q,
                starts_q: m.starts().iter().map(|r| to_quarters(*r)).collect(),
                len_q,
            });
            start_q += len_q;
        }
    }
    Geom { measures, systems, width: content_w + 2.0 * MARGIN }
}

/// 1段あたり `per` 小節で並べたときの SVG の (幅, 高さ)（SVG ユーザ単位）
pub fn svg_size(score: &Score, per: usize) -> (f64, f64) {
    let g = layout(score, per);
    (g.width * SP, g.height() * SP)
}

/// 表示領域（px）に収める配置を決める。戻り値は (1段あたりの小節数, 拡大率 px/SVG単位)。
///
/// 譜線間隔が `max_sp_px` を超えて大きくならないようにし、その大きさで収まる中では
/// 1段に多くの小節を並べる。
pub fn fit_layout(score: &Score, max_w_px: f64, max_h_px: f64, max_sp_px: f64) -> (usize, f64) {
    let max_scale = max_sp_px / SP;
    let mut best = (1, 0.0f64);
    for per in 1..=score.measures.len().max(1) {
        let (w, h) = svg_size(score, per);
        let sc = (max_w_px / w).min(max_h_px / h).min(max_scale);
        if sc >= best.1 * 0.99 {
            best = (per, sc);
        }
    }
    best
}

/// 表示領域の縦横比（幅/高さ）に最もよく収まる1段あたりの小節数
pub fn best_measures_per_system(score: &Score, aspect: f64) -> usize {
    let n = score.measures.len().max(1);
    (1..=n)
        .map(|per| {
            let g = layout(score, per);
            let scale = (aspect / g.width).min(1.0 / g.height());
            (per, scale)
        })
        .fold((1, 0.0), |best, cur| if cur.1 > best.1 * 1.0001 { cur } else { best })
        .0
}

/// SVG の (文字列, 幅, 高さ)。幅・高さは SVG ユーザ単位。
pub fn render_svg(score: &Score, opts: &SvgOptions) -> (String, f64, f64) {
    let g = layout(score, opts.measures_per_system);
    let (w, h) = (g.width * SP, g.height() * SP);
    let mut s = String::new();
    let _ = write!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w:.1}" height="{h:.1}" viewBox="0 0 {w:.1} {h:.1}">"#
    );
    if opts.background {
        let _ = write!(s, r#"<rect width="100%" height="100%" fill="{PAPER}"/>"#);
    }
    let _ = write!(s, r#"<g transform="scale({SP})" fill="{INK}" font-family="Bravura" font-size="4">"#);

    // 譜線
    for sys in 0..g.systems {
        let ms: Vec<&MeasureGeom> = g.measures.iter().filter(|m| m.system == sys).collect();
        let (Some(first), Some(last)) = (ms.first(), ms.last()) else { continue };
        let y = g.line_y(sys);
        rect(&mut s, first.x_ts - 0.4, y - 0.065, last.x_bar - first.x_ts + 0.4, 0.13, INK);
    }

    // フィードバックで使う: onset → (小節, イベント)
    let onsets = score.onsets();
    let note_class = |mi: usize, ei: usize| -> Option<Class> {
        let fb = opts.feedback?;
        let oi = onsets.iter().position(|o| o.measure == mi && o.event == ei)?;
        Some(match fb.notes.get(oi)?.err_pct() {
            Some(e) => classify(e),
            None => Class::Bad,
        })
    };

    let mut pending_tie: Option<(usize, f64)> = None;
    for (mi, (m, mg)) in score.measures.iter().zip(&g.measures).enumerate() {
        let y = g.line_y(mg.system);
        if mg.show_ts {
            glyph_str(&mut s, mg.x_ts, y - 1.0, &ts_digits(m.ts.num), None);
            glyph_str(&mut s, mg.x_ts, y + 1.0, &ts_digits(m.ts.den), None);
        }
        // 小節線
        let is_last = mi + 1 == score.measures.len();
        if is_last {
            rect(&mut s, mg.x_bar - 0.9, y - 2.0, 0.16, 4.0, INK);
            rect(&mut s, mg.x_bar - 0.5, y - 2.0, 0.5, 4.0, INK);
        } else {
            rect(&mut s, mg.x_bar - 0.08, y - 2.0, 0.16, 4.0, INK);
        }

        let beams = beam_groups(m);
        let beamed = |i: usize| beams.iter().find(|g| g.contains(&i));
        let stem_x = |i: usize| mg.xs[i] + NOTEHEAD_W - STEM_W;
        // 連桁グループごとの符幹の上端
        let nbeam = |base: u8| -> usize {
            match base {
                8 => 1,
                16 => 2,
                32 => 3,
                _ => 0,
            }
        };
        let group_top = |grp: &Vec<usize>| -> f64 {
            let maxb = grp.iter().map(|&i| nbeam(m.events[i].base)).max().unwrap_or(1);
            y - STEM_LEN - BEAM_GAP * (maxb.saturating_sub(1)) as f64
        };
        let mut tops: Vec<f64> = vec![y; m.events.len()];

        for (ei, e) in m.events.iter().enumerate() {
            let x = mg.xs[ei];
            let col = note_class(mi, ei);
            if e.kind == Kind::Rest {
                let gch = match e.base {
                    1 => '\u{E4E3}',
                    2 => '\u{E4E4}',
                    4 => '\u{E4E5}',
                    8 => '\u{E4E6}',
                    16 => '\u{E4E7}',
                    _ => '\u{E4E8}',
                };
                glyph(&mut s, x, y, gch, None);
                for d in 0..e.dots {
                    glyph(&mut s, x + 1.5 + 0.5 * d as f64, y - 0.5, '\u{E1E7}', None);
                }
                pending_tie = None;
                continue;
            }
            let head = match e.base {
                1 => '\u{E0A2}',
                2 => '\u{E0A3}',
                _ => '\u{E0A4}',
            };
            // タイの終点では前の音の色を引き継がない（発音しないので灰色）
            let tied_in = pending_tie.is_some();
            let fill = if tied_in { None } else { col.map(color) };
            glyph(&mut s, x, y, head, fill);
            for d in 0..e.dots {
                glyph(&mut s, x + NOTEHEAD_W + 0.35 + 0.5 * d as f64, y - 0.5, '\u{E1E7}', fill);
            }
            if e.base >= 2 {
                let top = match beamed(ei) {
                    Some(grp) => group_top(grp),
                    None => y - STEM_LEN,
                };
                tops[ei] = top;
                rect(&mut s, stem_x(ei), top, STEM_W, y - 0.17 - top, fill.unwrap_or(INK));
                if beamed(ei).is_none() && e.base >= 8 {
                    let f = match e.base {
                        8 => '\u{E240}',
                        16 => '\u{E242}',
                        _ => '\u{E244}',
                    };
                    glyph(&mut s, stem_x(ei), top, f, fill);
                }
            }
            // タイ
            if let Some((sys0, x0)) = pending_tie.take() {
                tie(&mut s, &g, (sys0, x0), (mg.system, x));
            }
            if e.tie {
                pending_tie = Some((mg.system, x + NOTEHEAD_W));
            }
        }

        // 連桁
        for grp in &beams {
            let top = group_top(grp);
            let maxb = grp.iter().map(|&i| nbeam(m.events[i].base)).max().unwrap_or(1);
            for level in 1..=maxb {
                let yb = top + BEAM_GAP * (level - 1) as f64;
                let has = |i: usize| nbeam(m.events[i].base) >= level;
                let mut k = 0;
                while k < grp.len() {
                    if !has(grp[k]) {
                        k += 1;
                        continue;
                    }
                    let mut j = k;
                    while j + 1 < grp.len() && has(grp[j + 1]) {
                        j += 1;
                    }
                    let (x0, x1) = if j > k {
                        (stem_x(grp[k]), stem_x(grp[j]) + STEM_W)
                    } else if k == 0 {
                        // 単独の短い連桁（右向き）
                        (stem_x(grp[k]), stem_x(grp[k]) + 1.1)
                    } else {
                        (stem_x(grp[k]) - 1.1 + STEM_W, stem_x(grp[k]) + STEM_W)
                    };
                    rect(&mut s, x0, yb, x1 - x0, BEAM_W, INK);
                    k = j + 1;
                }
            }
        }

        // 連符
        for (idx, num) in tuplet_groups(m) {
            let all_beamed = beams.iter().any(|g| idx.iter().all(|i| g.contains(i)));
            let x0 = mg.xs[idx[0]];
            let x1 = stem_x(*idx.last().unwrap()) + STEM_W;
            let top = idx.iter().map(|&i| tops[i]).fold(y - STEM_LEN, f64::min) - 1.0;
            let xm = (x0 + x1) / 2.0;
            glyph_str(&mut s, xm - 0.45, top + 0.6, &tuplet_digits(num), None);
            if !all_beamed {
                let gap = 0.8;
                rect(&mut s, x0, top, (xm - gap) - x0, 0.12, INK);
                rect(&mut s, xm + gap, top, x1 - (xm + gap), 0.12, INK);
                rect(&mut s, x0, top, 0.12, 0.6, INK);
                rect(&mut s, x1 - 0.12, top, 0.12, 0.6, INK);
            }
        }
    }

    // タップのフィードバック（譜線の下）: ズレは実寸では小さすぎて見えないので、方向付きの数値で示す
    if let Some(fb) = opts.feedback {
        enum Mark {
            Good,
            Off(f64),
            Missed,
            Extra,
        }
        // (段, x 中心, 印)
        let mut marks: Vec<(usize, f64, Mark)> = Vec::new();
        for (oi, n) in fb.notes.iter().enumerate() {
            let o = &onsets[oi];
            let mg = &g.measures[o.measure];
            let xn = mg.xs[o.event] + NOTEHEAD_W / 2.0;
            let mark = match n.err_q {
                None => Mark::Missed,
                Some(e) if classify(e * 100.0) == Class::Good => Mark::Good,
                Some(e) => Mark::Off(e * 100.0),
            };
            marks.push((mg.system, xn, mark));
        }
        for ex in &fb.extra {
            if let Some((sys, x)) = g.x_of(ex.pos_q) {
                marks.push((sys, x, Mark::Extra));
            }
        }
        marks.sort_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap_or(std::cmp::Ordering::Equal));

        // 段ごと・ラベル行ごとの、直前のラベルの右端。重なるときは2行目へ
        let mut last_right = vec![[f64::NEG_INFINITY; 2]; g.systems];
        for (sys, x, mark) in marks {
            let half = match &mark {
                Mark::Good => 0.3,
                Mark::Missed | Mark::Extra => 0.6,
                Mark::Off(p) => label_width(&digits_of(*p)) / 2.0,
            };
            let row = if x - half > last_right[sys][0] + 0.3 {
                0
            } else if x - half > last_right[sys][1] + 0.3 {
                1
            } else {
                0
            };
            last_right[sys][row] = x + half;
            let y = g.line_y(sys) + LABEL_Y0 + row as f64 * LABEL_DY;
            match mark {
                Mark::Good => {
                    let _ = write!(s, r#"<circle cx="{x:.3}" cy="{y:.3}" r="0.3" fill="{}"/>"#, color(Class::Good));
                }
                Mark::Missed => cross(&mut s, x, y, 0.55, color(Class::Bad)),
                Mark::Extra => plus(&mut s, x, y, 0.55, color(Class::Bad)),
                Mark::Off(p) => label(&mut s, x - half, y, &digits_of(p), p < 0.0, color(classify(p))),
            }
        }
    }

    s.push_str("</g></svg>");
    (s, w, h)
}

fn ts_digits(n: u32) -> String {
    n.to_string().chars().map(|c| char::from_u32(0xE080 + c.to_digit(10).unwrap()).unwrap()).collect()
}

fn tuplet_digits(n: u8) -> String {
    n.to_string().chars().map(|c| char::from_u32(0xE880 + c.to_digit(10).unwrap()).unwrap()).collect()
}

fn esc(c: char) -> String {
    format!("&#x{:X};", c as u32)
}

fn glyph(s: &mut String, x: f64, y: f64, c: char, fill: Option<&str>) {
    glyph_str(s, x, y, &c.to_string(), fill);
}

fn glyph_str(s: &mut String, x: f64, y: f64, text: &str, fill: Option<&str>) {
    let t: String = text.chars().map(esc).collect();
    match fill {
        Some(f) => {
            let _ = write!(s, r#"<text x="{x:.3}" y="{y:.3}" fill="{f}">{t}</text>"#);
        }
        None => {
            let _ = write!(s, r#"<text x="{x:.3}" y="{y:.3}">{t}</text>"#);
        }
    }
}

fn rect(s: &mut String, x: f64, y: f64, w: f64, h: f64, fill: &str) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let _ = write!(s, r#"<rect x="{x:.3}" y="{y:.3}" width="{w:.3}" height="{h:.3}" fill="{fill}"/>"#);
}

const DIGIT_W: f64 = 0.7;
const DIGIT_H: f64 = 1.2;
const DIGIT_ADV: f64 = 0.95;
const ARROW_W: f64 = 0.75;

/// 7セグメント風の数字（外部フォントに頼らない）
fn digit_path(d: char, x: f64, y: f64) -> String {
    let (w, h) = (DIGIT_W, DIGIT_H);
    let seg = |k: char| -> (f64, f64, f64, f64) {
        match k {
            'a' => (0.0, 0.0, w, 0.0),
            'b' => (w, 0.0, w, h / 2.0),
            'c' => (w, h / 2.0, w, h),
            'd' => (0.0, h, w, h),
            'e' => (0.0, h / 2.0, 0.0, h),
            'f' => (0.0, 0.0, 0.0, h / 2.0),
            _ => (0.0, h / 2.0, w, h / 2.0),
        }
    };
    if d == '1' {
        let xm = x + w * 0.6;
        return format!("M{:.3},{:.3}L{xm:.3},{y:.3}L{xm:.3},{:.3}", x + w * 0.15, y + h * 0.3, y + h);
    }
    let segs = match d {
        '0' => "abcdef",
        '1' => "bc",
        '2' => "abged",
        '3' => "abgcd",
        '4' => "fgbc",
        '5' => "afgcd",
        '6' => "afgedc",
        '7' => "abc",
        '8' => "abcdefg",
        _ => "abcdfg",
    };
    let mut p = String::new();
    for k in segs.chars() {
        let (x0, y0, x1, y1) = seg(k);
        let _ = write!(p, "M{:.3},{:.3}L{:.3},{:.3}", x + x0, y + y0, x + x1, y + y1);
    }
    p
}

fn digits_of(pct: f64) -> String {
    (pct.abs().round() as u32).min(99).to_string()
}

fn label_width(digits: &str) -> f64 {
    digits.len() as f64 * DIGIT_ADV - (DIGIT_ADV - DIGIT_W) + 0.25 + ARROW_W
}

/// 早い: ◀12 / 遅い: 12▶ を (x0, 縦中心 yc) から描く
fn label(s: &mut String, x0: f64, yc: f64, digits: &str, early: bool, c: &str) {
    let y = yc - DIGIT_H / 2.0;
    let arrow = |s: &mut String, x: f64, left: bool| {
        let (tip, base) = if left { (x, x + ARROW_W) } else { (x + ARROW_W, x) };
        let _ = write!(
            s,
            r#"<polygon points="{tip:.3},{yc:.3} {base:.3},{:.3} {base:.3},{:.3}" fill="{c}"/>"#,
            yc - 0.5,
            yc + 0.5
        );
    };
    let mut x = x0;
    if early {
        arrow(s, x, true);
        x += ARROW_W + 0.25;
    }
    let mut p = String::new();
    for d in digits.chars() {
        p.push_str(&digit_path(d, x, y));
        x += DIGIT_ADV;
    }
    let _ = write!(
        s,
        r#"<path d="{p}" fill="none" stroke="{c}" stroke-width="0.2" stroke-linecap="round" stroke-linejoin="round"/>"#
    );
    if !early {
        arrow(s, x - (DIGIT_ADV - DIGIT_W) + 0.25, false);
    }
}

fn plus(s: &mut String, x: f64, y: f64, r: f64, c: &str) {
    let _ = write!(
        s,
        r#"<path d="M{:.3},{y:.3}L{:.3},{y:.3}M{x:.3},{:.3}L{x:.3},{:.3}" stroke="{c}" stroke-width="0.25"/>"#,
        x - r,
        x + r,
        y - r,
        y + r
    );
}

fn cross(s: &mut String, x: f64, y: f64, r: f64, c: &str) {
    let _ = write!(
        s,
        r#"<path d="M{:.3},{:.3}L{:.3},{:.3}M{:.3},{:.3}L{:.3},{:.3}" stroke="{c}" stroke-width="0.25" stroke-linecap="round"/>"#,
        x - r,
        y - r,
        x + r,
        y + r,
        x - r,
        y + r,
        x + r,
        y - r
    );
}

/// 符頭の下に弧を描く。段をまたぐ場合は段末／段頭まで
fn tie(s: &mut String, g: &Geom, from: (usize, f64), to: (usize, f64)) {
    let arc = |s: &mut String, sys: usize, x0: f64, x1: f64| {
        let y = g.line_y(sys) + 0.55;
        let d = ((x1 - x0) * 0.15).clamp(0.4, 0.9);
        let xm = (x0 + x1) / 2.0;
        let _ = write!(
            s,
            r#"<path d="M{x0:.3},{y:.3} Q{xm:.3},{:.3} {x1:.3},{y:.3} Q{xm:.3},{:.3} {x0:.3},{y:.3}Z"/>"#,
            y + d * 2.0,
            y + d * 2.0 - 0.35
        );
    };
    let (s0, x0) = from;
    let (s1, x1) = to;
    if s0 == s1 {
        arc(s, s0, x0 + 0.1, x1 - 0.1);
    } else {
        arc(s, s0, x0 + 0.1, g.width - MARGIN);
        arc(s, s1, MARGIN + 0.5, x1 - 0.1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_without_panic_for_all_levels() {
        for l in crate::levels::levels() {
            for seed in 0..30 {
                let sc = crate::generate::generate(&l, seed);
                let p = sc.onset_quarters();
                let taps: Vec<f64> = p.iter().map(|x| 300.0 + 500.0 * x).collect();
                let r = crate::eval::evaluate(&p, &taps);
                for per in 1..=sc.measures.len() {
                    let (svg, w, h) =
                        render_svg(&sc, &SvgOptions { measures_per_system: per, feedback: r.as_ref(), background: true });
                    assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"));
                    assert!(w > 0.0 && h > 0.0);
                    assert!(!svg.contains("NaN"), "level {} seed {seed}", l.id);
                }
            }
        }
    }

    #[test]
    fn fit_layout_caps_size_and_packs_measures() {
        let sc = Score::parse("4/4: 4 4 4 4 | 4 4 4 4").unwrap();
        // 十分広い領域: 上限の大きさで1段に2小節
        let (per, scale) = fit_layout(&sc, 5000.0, 5000.0, 12.0);
        assert_eq!(per, 2);
        assert!((scale - 1.2).abs() < 1e-9);
        // 狭くて高い領域: 2段に分ける
        let (per, _) = fit_layout(&sc, 300.0, 2000.0, 100.0);
        assert_eq!(per, 1);
    }

    #[test]
    fn best_layout_prefers_more_systems_for_tall_areas() {
        let sc = Score::parse("4/4: 4 4 4 4 | 4 4 4 4 | 4 4 4 4").unwrap();
        assert_eq!(best_measures_per_system(&sc, 10.0), 3);
        assert_eq!(best_measures_per_system(&sc, 0.5), 1);
    }
}
