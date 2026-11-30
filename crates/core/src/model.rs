//! 楽譜のデータモデル。
//!
//! 位置・長さはすべて有理数 [`R`]（全音符 = 1）で表す。浮動小数を使わないので
//! 付点や連符の位置計算が厳密になる。

use num_rational::Ratio;
use num_traits::{ToPrimitive, Zero};

/// 全音符 = 1 とした有理数。
pub type R = Ratio<u32>;

/// 有理数（全音符単位）を四分音符単位の f64 に変換する。
pub fn to_quarters(r: R) -> f64 {
    r.to_f64().unwrap_or(0.0) * 4.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Note,
    Rest,
}

/// 連符。`actual` 個を `normal` 個分の長さで演奏する（3連符なら 3:2）。
/// 同じ `id` を持つ連続したイベントが1つの連符グループ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tuplet {
    pub actual: u8,
    pub normal: u8,
    pub id: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub kind: Kind,
    /// 音価の分母: 1=全, 2=二分, 4=四分, 8=八分, 16, 32
    pub base: u8,
    pub dots: u8,
    pub tuplet: Option<Tuplet>,
    /// 次の音符とタイで結ばれている
    pub tie: bool,
}

impl Event {
    pub fn note(base: u8) -> Self {
        Event { kind: Kind::Note, base, dots: 0, tuplet: None, tie: false }
    }

    pub fn rest(base: u8) -> Self {
        Event { kind: Kind::Rest, base, dots: 0, tuplet: None, tie: false }
    }

    pub fn is_note(&self) -> bool {
        self.kind == Kind::Note
    }

    /// 記譜上の長さ（連符補正なし）
    pub fn written(&self) -> R {
        let b = R::new(1, self.base as u32);
        let p = 1u32 << self.dots;
        b * R::new(2 * p - 1, p)
    }

    /// 実際の長さ（連符補正あり）
    pub fn duration(&self) -> R {
        match self.tuplet {
            Some(t) => self.written() * R::new(t.normal as u32, t.actual as u32),
            None => self.written(),
        }
    }
}

/// 拍子。`groups` は拍のまとまり（連桁・カウント・拍頭の定義に使う）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeSignature {
    pub num: u32,
    pub den: u32,
    pub groups: Vec<R>,
}

impl TimeSignature {
    /// 標準的なグルーピングで拍子を作る。
    /// - 6/8, 9/8, 12/8 など: 付点四分ずつ（複合拍子）
    /// - 5/8 → 2+3, 7/8 → 2+2+3
    /// - それ以外: 分母の音価ずつ
    pub fn new(num: u32, den: u32) -> Self {
        let units: Vec<u32> = if den >= 8 && num.is_multiple_of(3) && num > 3 {
            vec![3; (num / 3) as usize]
        } else if den >= 8 && num == 5 {
            vec![2, 3]
        } else if den >= 8 && num == 7 {
            vec![2, 2, 3]
        } else if den >= 8 && num == 3 {
            vec![3]
        } else if den >= 8 && num.is_multiple_of(2) {
            vec![2; (num / 2) as usize]
        } else {
            vec![1; num as usize]
        };
        Self::with_groups(num, den, &units)
    }

    /// 分母単位の個数でグルーピングを指定する（例: 7/8 を 3+2+2 → `&[3,2,2]`）。
    pub fn with_groups(num: u32, den: u32, units: &[u32]) -> Self {
        debug_assert_eq!(units.iter().sum::<u32>(), num);
        TimeSignature { num, den, groups: units.iter().map(|&u| R::new(u, den)).collect() }
    }

    /// 1小節の長さ
    pub fn len(&self) -> R {
        R::new(self.num, self.den)
    }

    /// 付点四分を拍とする複合拍子か
    pub fn is_compound(&self) -> bool {
        self.groups.iter().all(|g| *g == R::new(3, 8))
    }

    /// 各グループの開始位置（小節頭からの位置）
    pub fn group_starts(&self) -> Vec<R> {
        let mut acc = R::zero();
        self.groups
            .iter()
            .map(|g| {
                let s = acc;
                acc += *g;
                s
            })
            .collect()
    }

    /// 小節内の位置 `pos` が属するグループ番号
    pub fn group_of(&self, pos: R) -> usize {
        let mut acc = R::zero();
        for (i, g) in self.groups.iter().enumerate() {
            acc += *g;
            if pos < acc {
                return i;
            }
        }
        self.groups.len().saturating_sub(1)
    }

    pub fn label(&self) -> String {
        format!("{}/{}", self.num, self.den)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Measure {
    pub ts: TimeSignature,
    pub events: Vec<Event>,
}

impl Measure {
    pub fn total(&self) -> R {
        self.events.iter().map(|e| e.duration()).fold(R::zero(), |a, b| a + b)
    }

    pub fn is_complete(&self) -> bool {
        self.total() == self.ts.len()
    }

    /// 各イベントの小節内開始位置
    pub fn starts(&self) -> Vec<R> {
        let mut acc = R::zero();
        self.events
            .iter()
            .map(|e| {
                let s = acc;
                acc += e.duration();
                s
            })
            .collect()
    }
}

/// 打鍵すべき位置（発音点）
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Onset {
    /// 曲頭からの位置（全音符単位）
    pub pos: R,
    pub measure: usize,
    pub event: usize,
}

impl Onset {
    pub fn quarters(&self) -> f64 {
        to_quarters(self.pos)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Score {
    pub measures: Vec<Measure>,
}

impl Score {
    /// 各小節の曲頭からの開始位置
    pub fn measure_starts(&self) -> Vec<R> {
        let mut acc = R::zero();
        self.measures
            .iter()
            .map(|m| {
                let s = acc;
                acc += m.ts.len();
                s
            })
            .collect()
    }

    pub fn total(&self) -> R {
        self.measures.iter().map(|m| m.ts.len()).fold(R::zero(), |a, b| a + b)
    }

    /// 打鍵すべき位置の一覧。休符と、タイで前の音とつながった音符は含まない。
    pub fn onsets(&self) -> Vec<Onset> {
        let mut out = Vec::new();
        let mut tied_from_prev = false;
        for (mi, (m, ms)) in self.measures.iter().zip(self.measure_starts()).enumerate() {
            for (ei, (e, s)) in m.events.iter().zip(m.starts()).enumerate() {
                if e.is_note() {
                    if !tied_from_prev {
                        out.push(Onset { pos: ms + s, measure: mi, event: ei });
                    }
                    tied_from_prev = e.tie;
                } else {
                    tied_from_prev = false;
                }
            }
        }
        out
    }

    /// 四分音符単位の発音位置
    pub fn onset_quarters(&self) -> Vec<f64> {
        self.onsets().iter().map(|o| o.quarters()).collect()
    }

    /// 簡易 DSL から譜面を作る。
    ///
    /// ```text
    /// 4/4: 4 8 8 r4 4 | 2~ 4 4 | 6/8: 4. 3:2[8 8 8]
    /// ```
    /// - 数字 = 音価の分母、`.` = 付点、`r` = 休符、`~` = 次の音へのタイ
    /// - `a:n[...]` = 連符、`num/den:` = 拍子（以降の小節に適用）
    pub fn parse(src: &str) -> Result<Score, String> {
        let mut ts = TimeSignature::new(4, 4);
        let mut measures = Vec::new();
        let mut next_id = 0;
        for (i, chunk) in src.split('|').enumerate() {
            let mut body = chunk.trim();
            if let Some((head, rest)) = body.split_once(':') {
                // "6/8:" の形なら拍子指定（連符の "3:2[" と区別する）
                if let Some((n, d)) = head.trim().split_once('/') {
                    let n: u32 = n.trim().parse().map_err(|_| format!("bad time signature: {head}"))?;
                    let d: u32 = d.trim().parse().map_err(|_| format!("bad time signature: {head}"))?;
                    ts = TimeSignature::new(n, d);
                    body = rest.trim();
                }
            }
            let events = parse_events(body, &mut next_id)?;
            let m = Measure { ts: ts.clone(), events };
            if !m.is_complete() {
                return Err(format!(
                    "measure {} has length {} but time signature {} requires {}",
                    i + 1,
                    m.total(),
                    ts.label(),
                    ts.len()
                ));
            }
            measures.push(m);
        }
        Ok(Score { measures })
    }
}

/// イベント列の DSL をパースする（拍子・小節線は含まない）。
pub fn parse_events(src: &str, next_tuplet_id: &mut u32) -> Result<Vec<Event>, String> {
    let mut out = Vec::new();
    let mut rest = src.trim();
    while !rest.is_empty() {
        // 連符 "a:n[ ... ]"
        if let Some(open) = rest.find('[') {
            let head = &rest[..open];
            if !head.contains(char::is_whitespace) && head.contains(':') {
                let (a, n) = head.split_once(':').unwrap();
                let actual: u8 = a.parse().map_err(|_| format!("bad tuplet: {head}"))?;
                let normal: u8 = n.parse().map_err(|_| format!("bad tuplet: {head}"))?;
                let close = rest.find(']').ok_or_else(|| "unclosed tuplet".to_string())?;
                let id = *next_tuplet_id;
                *next_tuplet_id += 1;
                for tok in rest[open + 1..close].split_whitespace() {
                    let mut e = parse_token(tok)?;
                    e.tuplet = Some(Tuplet { actual, normal, id });
                    out.push(e);
                }
                rest = rest[close + 1..].trim_start();
                continue;
            }
        }
        let (tok, tail) = match rest.find(char::is_whitespace) {
            Some(i) => (&rest[..i], rest[i..].trim_start()),
            None => (rest, ""),
        };
        out.push(parse_token(tok)?);
        rest = tail;
    }
    Ok(out)
}

fn parse_token(tok: &str) -> Result<Event, String> {
    let mut s = tok;
    let kind = if let Some(t) = s.strip_prefix('r') {
        s = t;
        Kind::Rest
    } else {
        Kind::Note
    };
    let tie = if let Some(t) = s.strip_suffix('~') {
        s = t;
        true
    } else {
        false
    };
    let dots = s.chars().rev().take_while(|&c| c == '.').count() as u8;
    let num = &s[..s.len() - dots as usize];
    let base: u8 = num.parse().map_err(|_| format!("bad token: {tok}"))?;
    if ![1, 2, 4, 8, 16, 32].contains(&base) {
        return Err(format!("unsupported note value: {tok}"));
    }
    Ok(Event { kind, base, dots, tuplet: None, tie: tie && kind == Kind::Note })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(v: &[f64]) -> Vec<f64> {
        v.to_vec()
    }

    #[test]
    fn durations() {
        assert_eq!(Event::note(4).duration(), R::new(1, 4));
        let mut e = Event::note(4);
        e.dots = 1;
        assert_eq!(e.duration(), R::new(3, 8));
        e.dots = 2;
        assert_eq!(e.duration(), R::new(7, 16));
        let mut t = Event::note(8);
        t.tuplet = Some(Tuplet { actual: 3, normal: 2, id: 0 });
        assert_eq!(t.duration(), R::new(1, 12));
    }

    #[test]
    fn onsets_simple() {
        let s = Score::parse("4/4: 4 8 8 r4 4").unwrap();
        assert_eq!(s.onset_quarters(), q(&[0.0, 1.0, 1.5, 3.0]));
    }

    #[test]
    fn onsets_tie_across_barline() {
        let s = Score::parse("4/4: 2 4 4~ | 4 4 2").unwrap();
        assert_eq!(s.onset_quarters(), q(&[0.0, 2.0, 3.0, 5.0, 6.0]));
    }

    #[test]
    fn onsets_compound_and_triplet() {
        let s = Score::parse("6/8: 4. 8 8 8 | 2/4: 3:2[8 8 8] 4").unwrap();
        let o = s.onset_quarters();
        let expect = [0.0, 1.5, 2.0, 2.5, 3.0, 3.0 + 1.0 / 3.0, 3.0 + 2.0 / 3.0, 4.0];
        assert_eq!(o.len(), expect.len());
        for (a, b) in o.iter().zip(expect) {
            assert!((a - b).abs() < 1e-9, "{o:?}");
        }
        assert!(s.measures[0].ts.is_compound());
    }

    #[test]
    fn parse_rejects_wrong_length() {
        assert!(Score::parse("4/4: 4 4 4").is_err());
    }

    #[test]
    fn groupings() {
        assert_eq!(TimeSignature::new(7, 8).groups, vec![R::new(2, 8), R::new(2, 8), R::new(3, 8)]);
        assert_eq!(TimeSignature::new(12, 8).groups.len(), 4);
        assert_eq!(TimeSignature::new(3, 4).groups.len(), 3);
        let ts = TimeSignature::new(6, 8);
        assert_eq!(ts.group_of(R::new(2, 8)), 0);
        assert_eq!(ts.group_of(R::new(3, 8)), 1);
    }
}
