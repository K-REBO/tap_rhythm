//! 端末向けのテキスト描画。
//!
//! 時間に比例した横位置（四分音符あたり `cpq` 桁）に記号を置く。
//! - [`TextMode::Notation`]: Unicode の音符・休符記号＋連桁線・連符・タイ
//! - [`TextMode::Grid`]: 拍カウント（1 e & a）と ● のリズムグリッド
//!
//! 評価結果を渡すと、各音の判定（✓ ← →）と実際のタップ位置（▲）を重ねて描く。

use num_traits::ToPrimitive;

use crate::eval::EvalResult;
use crate::model::{to_quarters, Kind, Score, R};

/// ズレ（四分音符に対する %）がこの範囲なら「良い」
pub const GOOD_PCT: f64 = 5.0;
/// この範囲なら「惜しい」、超えたら「悪い」
pub const OK_PCT: f64 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Plain,
    Dim,
    Accent,
    Good,
    Warn,
    Bad,
}

pub fn classify(err_pct: f64) -> Class {
    let a = err_pct.abs();
    if a <= GOOD_PCT {
        Class::Good
    } else if a <= OK_PCT {
        Class::Warn
    } else {
        Class::Bad
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seg {
    pub text: String,
    pub class: Class,
}

pub type Line = Vec<Seg>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextMode {
    Notation,
    Grid,
}

#[derive(Clone, Debug)]
pub struct TextOptions<'a> {
    pub mode: TextMode,
    pub max_width: usize,
    pub feedback: Option<&'a EvalResult>,
}

/// 1行分の各トラック
struct Canvas {
    cells: Vec<(char, Class)>,
}

impl Canvas {
    fn new(w: usize) -> Self {
        Canvas { cells: vec![(' ', Class::Plain); w] }
    }

    fn put(&mut self, x: usize, s: &str, class: Class) {
        for (i, ch) in s.chars().enumerate() {
            if let Some(c) = self.cells.get_mut(x + i) {
                *c = (ch, class);
            }
        }
    }

    fn get(&self, x: usize) -> char {
        self.cells.get(x).map_or(' ', |c| c.0)
    }

    fn into_line(self) -> Line {
        let mut out: Line = Vec::new();
        for (ch, class) in self.cells {
            match out.last_mut() {
                Some(seg) if seg.class == class => seg.text.push(ch),
                _ => out.push(Seg { text: ch.to_string(), class }),
            }
        }
        // 行末の空白を落とす
        while let Some(last) = out.last_mut() {
            let t = last.text.trim_end().to_string();
            if t.is_empty() {
                out.pop();
            } else {
                last.text = t;
                break;
            }
        }
        out
    }
}

struct MeasureLayout {
    row: usize,
    /// 拍子記号を書く位置
    x_head: usize,
    show_ts: bool,
    /// 小節本体（位置0）の桁
    x_body: usize,
    /// 小節線の桁
    x_bar: usize,
    start_q: f64,
    len_q: f64,
    /// 各イベントの桁
    xs: Vec<usize>,
}

struct Layout {
    cpq: f64,
    measures: Vec<MeasureLayout>,
    rows: usize,
    row_width: Vec<usize>,
}

impl Layout {
    fn new(score: &Score, max_width: usize) -> Self {
        // 最短のイベントでも2桁取れる密度にする
        let min_q = score
            .measures
            .iter()
            .flat_map(|m| m.events.iter())
            .map(|e| to_quarters(e.duration()))
            .fold(f64::INFINITY, f64::min);
        let cpq = if min_q.is_finite() { (2.0 / min_q).ceil().max(8.0) } else { 8.0 };

        let mut measures = Vec::new();
        let mut row = 0;
        let mut x = 0;
        let mut row_width = vec![0];
        let mut prev_ts = None;
        for (m, ms) in score.measures.iter().zip(score.measure_starts()) {
            let show_ts = prev_ts != Some(&m.ts) || x == 0;
            prev_ts = Some(&m.ts);
            let head = if show_ts { m.ts.label().chars().count() + 1 } else { 0 };
            let len_q = to_quarters(m.ts.len());
            let body = (len_q * cpq).round() as usize;
            let width = head + 1 + body + 1;
            if x > 0 && x + width > max_width {
                row += 1;
                x = 0;
                row_width.push(0);
            }
            let x_head = x;
            let x_body = x + head + 1;
            let starts = m.starts();
            let xs = starts.iter().map(|s| x_body + (to_quarters(*s) * cpq).round() as usize).collect();
            let x_bar = x_body + body;
            measures.push(MeasureLayout {
                row,
                x_head,
                show_ts,
                x_body,
                x_bar,
                start_q: to_quarters(ms),
                len_q,
                xs,
            });
            x = x_bar + 1;
            row_width[row] = x;
        }
        Layout { cpq, measures, rows: row + 1, row_width }
    }

    /// 曲頭からの位置（四分音符単位）→ (行, 桁)
    fn col_of(&self, pos_q: f64) -> Option<(usize, usize)> {
        let last = self.measures.last()?;
        if pos_q < -0.5 || pos_q > last.start_q + last.len_q + 0.5 {
            return None;
        }
        let m = self
            .measures
            .iter()
            .rev()
            .find(|m| pos_q >= m.start_q - 0.5 / self.cpq)
            .unwrap_or(&self.measures[0]);
        let off = ((pos_q - m.start_q) * self.cpq).round() as i64;
        let x = (m.x_body as i64 + off).clamp(m.x_body as i64 - 1, m.x_bar as i64);
        Some((m.row, x as usize))
    }
}

fn note_glyph(base: u8, beamed: bool) -> char {
    match (base, beamed) {
        (1, _) => '\u{1D15D}',
        (2, _) => '\u{1D15E}',
        (4, _) | (_, true) => '\u{2669}',
        (8, false) => '\u{266A}',
        (16, false) => '\u{1D161}',
        _ => '\u{1D162}',
    }
}

fn rest_glyph(base: u8) -> char {
    match base {
        1 => '\u{1D13B}',
        2 => '\u{1D13C}',
        4 => '\u{1D13D}',
        8 => '\u{1D13E}',
        16 => '\u{1D13F}',
        _ => '\u{1D140}',
    }
}

fn beam_count(base: u8) -> u8 {
    match base {
        8 => 1,
        16 => 2,
        _ => 3,
    }
}

/// 小節内の連桁グループ（2音以上のもの）。拍グループをまたがず、休符で切れる。
pub fn beam_groups(m: &crate::model::Measure) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    let mut cur_group = usize::MAX;
    for (i, (e, s)) in m.events.iter().zip(m.starts()).enumerate() {
        let g = m.ts.group_of(s);
        let beamable = e.kind == Kind::Note && e.base >= 8;
        if !beamable || g != cur_group {
            if cur.len() >= 2 {
                out.push(std::mem::take(&mut cur));
            }
            cur.clear();
        }
        if beamable {
            cur.push(i);
            cur_group = g;
        } else {
            cur_group = usize::MAX;
        }
    }
    if cur.len() >= 2 {
        out.push(cur);
    }
    out
}

/// 連符グループ: (小節内イベント番号の範囲, 数字)
pub fn tuplet_groups(m: &crate::model::Measure) -> Vec<(Vec<usize>, u8)> {
    let mut out: Vec<(Vec<usize>, u8)> = Vec::new();
    let mut last_id = None;
    for (i, e) in m.events.iter().enumerate() {
        match e.tuplet {
            Some(t) if last_id == Some(t.id) => out.last_mut().unwrap().0.push(i),
            Some(t) => {
                out.push((vec![i], t.actual));
                last_id = Some(t.id);
            }
            None => last_id = None,
        }
    }
    out
}

/// グループ内のカウント表示位置とラベル
fn count_labels(group_len: R) -> Vec<(R, &'static str)> {
    if group_len == R::new(1, 4) {
        vec![(R::new(1, 16), "e"), (R::new(1, 8), "&"), (R::new(3, 16), "a")]
    } else if group_len == R::new(3, 8) {
        vec![(R::new(1, 8), "&"), (R::new(1, 4), "a")]
    } else if group_len == R::new(1, 2) {
        vec![(R::new(1, 4), "&")]
    } else {
        vec![]
    }
}

pub fn render(score: &Score, opts: &TextOptions) -> Vec<Line> {
    let lay = Layout::new(score, opts.max_width);
    let onsets = score.onsets();
    // (小節, イベント) → onset 番号
    let onset_of = |mi: usize, ei: usize| onsets.iter().position(|o| o.measure == mi && o.event == ei);
    let fb = opts.feedback;

    let mk = || -> Vec<Canvas> { (0..lay.rows).map(|r| Canvas::new(lay.row_width[r] + 2)).collect() };
    let mut top = mk(); // 連符 / カウント
    let mut beam = mk();
    let mut main = mk(); // 音符 / グリッド
    let mut tie = mk();
    let mut judge = mk();
    let mut you = mk();

    let mut pending_tie: Option<(usize, usize)> = None; // (row, x) タイの始点

    for (mi, (m, ml)) in score.measures.iter().zip(&lay.measures).enumerate() {
        let r = ml.row;
        if ml.show_ts {
            main[r].put(ml.x_head, &m.ts.label(), Class::Accent);
        }
        main[r].put(ml.x_bar, "│", Class::Dim);

        match opts.mode {
            TextMode::Notation => {
                let beams = beam_groups(m);
                let beamed = |i: usize| beams.iter().any(|g| g.contains(&i));
                for (ei, e) in m.events.iter().enumerate() {
                    let x = ml.xs[ei];
                    if e.kind == Kind::Note {
                        main[r].put(x, &note_glyph(e.base, beamed(ei)).to_string(), Class::Plain);
                    } else {
                        main[r].put(x, &rest_glyph(e.base).to_string(), Class::Plain);
                    }
                    if e.dots > 0 {
                        main[r].put(x + 1, &".".repeat(e.dots as usize), Class::Plain);
                    }
                }
                // 連桁
                for g in &beams {
                    for w in g.windows(2) {
                        let (a, b) = (w[0], w[1]);
                        let n = beam_count(m.events[a].base).min(beam_count(m.events[b].base));
                        let ch = match n {
                            1 => '─',
                            2 => '═',
                            _ => '≡',
                        };
                        for x in ml.xs[a]..=ml.xs[b] {
                            beam[r].put(x, &ch.to_string(), Class::Dim);
                        }
                    }
                    let first = ml.xs[g[0]];
                    let last = ml.xs[*g.last().unwrap()];
                    let dbl = |x: usize, c: &Canvas| c.get(x + 1) == '═' || c.get(x.wrapping_sub(1)) == '═';
                    let (l, rr) = if dbl(first, &beam[r]) { ("╒", "╕") } else { ("┌", "┐") };
                    beam[r].put(first, l, Class::Dim);
                    let rr = if beam[r].get(last.wrapping_sub(1)) == '═' { "╕" } else if rr == "╕" { "┐" } else { rr };
                    beam[r].put(last, rr, Class::Dim);
                    for &i in &g[1..g.len() - 1] {
                        let x = ml.xs[i];
                        let j = if beam[r].get(x - 1) == '═' || beam[r].get(x + 1) == '═' { "╤" } else { "┬" };
                        beam[r].put(x, j, Class::Dim);
                    }
                }
                // 連符
                for (idx, n) in tuplet_groups(m) {
                    let x0 = ml.xs[idx[0]];
                    let x1 = ml.xs[*idx.last().unwrap()];
                    let label = n.to_string();
                    if x1 > x0 + 2 {
                        for x in x0..=x1 {
                            top[r].put(x, "─", Class::Dim);
                        }
                        top[r].put(x0, "┌", Class::Dim);
                        top[r].put(x1, "┐", Class::Dim);
                    }
                    top[r].put((x0 + x1) / 2, &label, Class::Accent);
                }
                // タイ
                for (ei, e) in m.events.iter().enumerate() {
                    let x = ml.xs[ei];
                    if let Some((pr, px)) = pending_tie.take()
                        && e.is_note() {
                            draw_tie(&mut tie, (pr, px), (r, x), &lay);
                        }
                    if e.is_note() && e.tie {
                        pending_tie = Some((r, x + 1 + e.dots as usize));
                    }
                }
            }
            TextMode::Grid => {
                // カウント
                for (g, (gs, gl)) in m.ts.group_starts().iter().zip(&m.ts.groups).enumerate() {
                    let x = ml.x_body + (to_quarters(*gs) * lay.cpq).round() as usize;
                    top[r].put(x, &((g + 1) % 10).to_string(), Class::Accent);
                    for (off, lab) in count_labels(*gl) {
                        let xx = ml.x_body + (to_quarters(*gs + off) * lay.cpq).round() as usize;
                        top[r].put(xx, lab, Class::Dim);
                        if main[r].get(xx) == ' ' {
                            main[r].put(xx, "·", Class::Dim);
                        }
                    }
                    if main[r].get(x) == ' ' {
                        main[r].put(x, "·", Class::Dim);
                    }
                }
                // 音
                let mut tied_prev = ei_tied_from_prev(score, mi);
                for (ei, e) in m.events.iter().enumerate() {
                    let x = ml.xs[ei];
                    let end = if ei + 1 < m.events.len() { ml.xs[ei + 1] } else { ml.x_bar };
                    if e.is_note() {
                        let ch = if tied_prev { "─" } else { "●" };
                        main[r].put(x, ch, Class::Plain);
                        for xx in x + 1..end {
                            main[r].put(xx, "─", Class::Dim);
                        }
                        tied_prev = e.tie;
                    } else {
                        tied_prev = false;
                    }
                }
            }
        }

        // フィードバック
        if let Some(fb) = fb {
            for ei in 0..m.events.len() {
                let Some(oi) = onset_of(mi, ei) else { continue };
                let Some(nr) = fb.notes.get(oi) else { continue };
                let x = ml.xs[ei];
                match nr.err_pct() {
                    None => {
                        judge[r].put(x, "✗", Class::Bad);
                        if opts.mode == TextMode::Grid {
                            main[r].put(x, "○", Class::Bad);
                        }
                    }
                    Some(e) => {
                        let cls = classify(e);
                        let mark = if cls == Class::Good {
                            "✓"
                        } else if e < 0.0 {
                            "←"
                        } else {
                            "→"
                        };
                        judge[r].put(x, mark, cls);
                        if opts.mode == TextMode::Grid {
                            main[r].put(x, "●", cls);
                        }
                    }
                }
            }
        }
    }

    if let Some(fb) = fb {
        for n in &fb.notes {
            if let Some(e) = n.err_q
                && let Some((r, x)) = lay.col_of(n.pos_q + e) {
                    you[r].put(x, "▲", classify(e * 100.0));
                }
        }
        for ex in &fb.extra {
            if let Some((r, x)) = lay.col_of(ex.pos_q) {
                you[r].put(x, "✕", Class::Bad);
            }
        }
    }

    let mut lines = Vec::new();
    let mut tracks: Vec<Vec<Canvas>> = match opts.mode {
        TextMode::Notation => vec![top, beam, main, tie],
        TextMode::Grid => vec![top, main],
    };
    if fb.is_some() {
        if opts.mode == TextMode::Notation {
            tracks.push(judge);
        }
        tracks.push(you);
    }
    // 行ごとに縦に並べる
    let mut per_row: Vec<Vec<Line>> = (0..lay.rows).map(|_| Vec::new()).collect();
    for track in tracks {
        for (r, c) in track.into_iter().enumerate() {
            per_row[r].push(c.into_line());
        }
    }
    for (r, rows) in per_row.into_iter().enumerate() {
        if r > 0 {
            lines.push(Vec::new());
        }
        lines.extend(rows);
    }
    lines
}

/// 小節 mi の最初の音符が前の小節からタイでつながっているか
fn ei_tied_from_prev(score: &Score, mi: usize) -> bool {
    if mi == 0 {
        return false;
    }
    score.measures[mi - 1].events.last().is_some_and(|e| e.is_note() && e.tie)
}

fn draw_tie(tie: &mut [Canvas], from: (usize, usize), to: (usize, usize), lay: &Layout) {
    let (r0, x0) = from;
    let (r1, x1) = to;
    if r0 == r1 {
        if x1 <= x0 + 1 {
            tie[r0].put(x0.min(x1.saturating_sub(1)), "‿", Class::Dim);
        } else {
            tie[r0].put(x0, "╰", Class::Dim);
            for x in x0 + 1..x1 - 1 {
                tie[r0].put(x, "─", Class::Dim);
            }
            tie[r0].put(x1 - 1, "╯", Class::Dim);
        }
    } else {
        tie[r0].put(x0, "╰", Class::Dim);
        for x in x0 + 1..lay.row_width[r0] {
            tie[r0].put(x, "─", Class::Dim);
        }
        for x in 0..x1.saturating_sub(1) {
            tie[r1].put(x, "─", Class::Dim);
        }
        tie[r1].put(x1.saturating_sub(1), "╯", Class::Dim);
    }
}

/// 有理数の小節内位置を表示用に（デバッグ用）
pub fn fmt_pos(r: R) -> String {
    format!("{:.3}", r.to_f64().unwrap_or(0.0) * 4.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::evaluate;

    fn plain(lines: &[Line]) -> Vec<String> {
        lines.iter().map(|l| l.iter().map(|s| s.text.as_str()).collect()).collect()
    }

    #[test]
    fn grid_renders_onsets() {
        let s = Score::parse("4/4: 4 8 8 r4 4").unwrap();
        let out = plain(&render(&s, &TextOptions { mode: TextMode::Grid, max_width: 200, feedback: None }));
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].matches('●').count(), 4, "{out:?}");
        assert!(out[0].contains('1') && out[0].contains('&'));
    }

    #[test]
    fn notation_with_feedback() {
        let s = Score::parse("4/4: 8 8 4 3:2[8 8 8] 4~ | 4 2.").unwrap();
        let p = s.onset_quarters();
        let taps: Vec<f64> = p.iter().map(|x| 1000.0 + 500.0 * x).collect();
        let r = evaluate(&p, &taps).unwrap();
        let lines = render(&s, &TextOptions { mode: TextMode::Notation, max_width: 200, feedback: Some(&r) });
        let out = plain(&lines);
        assert!(out.iter().any(|l| l.contains('3')), "{out:#?}");
        assert!(out.iter().any(|l| l.contains('╯')), "{out:#?}");
        assert_eq!(out.iter().map(|l| l.matches('✓').count()).sum::<usize>(), p.len());
    }

    #[test]
    fn wraps_rows() {
        let s = Score::parse("4/4: 1 | 1 | 1 | 1").unwrap();
        let out = render(&s, &TextOptions { mode: TextMode::Grid, max_width: 80, feedback: None });
        assert!(out.iter().any(|l| l.is_empty()));
    }
}
