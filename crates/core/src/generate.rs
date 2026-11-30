//! レベル定義からランダムな譜面を生成する。

use num_traits::Zero;

use crate::levels::Level;
use crate::model::{parse_events, Event, Measure, Score, TimeSignature, R};
use crate::rng::Rng;

struct ParsedCell {
    events: Vec<Event>,
    len: R,
    weight: u32,
}

/// `seed` が同じなら同じ譜面になる。
pub fn generate(level: &Level, seed: u64) -> Score {
    let mut rng = Rng::new(seed);
    let cells = parse_cells(level);
    // 打鍵数が少なすぎる譜面は練習にならないので作り直す
    let mut last = Score::default();
    for _ in 0..50 {
        let s = try_generate(level, &cells, &mut rng);
        let n = s.onsets().len();
        if n >= 4 && n * 2 >= total_groups(&s) {
            return s;
        }
        last = s;
    }
    last
}

fn total_groups(s: &Score) -> usize {
    s.measures.iter().map(|m| m.ts.groups.len()).sum()
}

fn parse_cells(level: &Level) -> Vec<ParsedCell> {
    let mut dummy = 0;
    level
        .cells
        .iter()
        .map(|c| {
            let events = parse_events(c.src, &mut dummy)
                .unwrap_or_else(|e| panic!("level {} cell {:?}: {e}", level.id, c.src));
            let len = events.iter().map(|e| e.duration()).fold(R::zero(), |a, b| a + b);
            ParsedCell { events, len, weight: c.weight }
        })
        .collect()
}

fn try_generate(level: &Level, cells: &[ParsedCell], rng: &mut Rng) -> Score {
    let pick_ts = |rng: &mut Rng| level.meters[rng.below(level.meters.len())].clone();
    let fixed = pick_ts(rng);
    let mut next_tuplet = 0u32;
    let mut measures = Vec::new();
    // セルの先頭イベントかどうか（タイはセル境界にだけ入れる）
    let mut cell_heads: Vec<Vec<bool>> = Vec::new();
    let mut prev_ts: Option<TimeSignature> = None;

    for _ in 0..level.measures {
        let mut ts = if level.change_meter { pick_ts(rng) } else { fixed.clone() };
        // 変拍子レベルでも同じ拍子が続きすぎないよう、1回だけ引き直す
        if level.change_meter && prev_ts.as_ref() == Some(&ts) && level.meters.len() > 1 {
            ts = pick_ts(rng);
        }
        let (events, heads) = fill_measure(&ts, cells, rng, &mut next_tuplet);
        prev_ts = Some(ts.clone());
        measures.push(Measure { ts, events });
        cell_heads.push(heads);
    }

    // タイ: セル境界をまたぐ 音符→音符 に確率で付ける（連符の内外にはかけない）
    if level.tie_prob > 0.0 {
        let flat: Vec<(usize, usize)> = measures
            .iter()
            .enumerate()
            .flat_map(|(mi, m)| (0..m.events.len()).map(move |ei| (mi, ei)))
            .collect();
        for w in flat.windows(2) {
            let (a, b) = (w[0], w[1]);
            if !cell_heads[b.0][b.1] {
                continue;
            }
            let ea = &measures[a.0].events[a.1];
            let eb = &measures[b.0].events[b.1];
            if ea.is_note() && eb.is_note() && ea.tuplet.is_none() && eb.tuplet.is_none() && rng.chance(level.tie_prob)
            {
                measures[a.0].events[a.1].tie = true;
            }
        }
    }
    Score { measures }
}

/// 1小節をセルで埋める。長さ L のセルは、k 個のグループの和が L になり、
/// かつ開始グループ番号が k の倍数のとき（拍の構造に整列しているとき）だけ置ける。
fn fill_measure(
    ts: &TimeSignature,
    cells: &[ParsedCell],
    rng: &mut Rng,
    next_tuplet: &mut u32,
) -> (Vec<Event>, Vec<bool>) {
    let groups = &ts.groups;
    let mut events = Vec::new();
    let mut heads = Vec::new();
    let mut i = 0;
    while i < groups.len() {
        let mut cands: Vec<(&(usize, usize), u32)> = Vec::new();
        let mut owned: Vec<(usize, usize)> = Vec::new();
        for (ci, cell) in cells.iter().enumerate() {
            let mut sum = R::zero();
            for k in 1..=groups.len() - i {
                sum += groups[i + k - 1];
                if sum == cell.len && i % k == 0 {
                    owned.push((ci, k));
                }
                if sum >= cell.len {
                    break;
                }
            }
        }
        for o in &owned {
            cands.push((o, cells[o.0].weight));
        }
        match rng.weighted(&cands) {
            Some(&(ci, k)) => {
                let mut map: Vec<(u32, u32)> = Vec::new();
                for (n, e) in cells[ci].events.iter().enumerate() {
                    let mut e = e.clone();
                    if let Some(t) = e.tuplet.as_mut() {
                        let id = match map.iter().find(|(old, _)| *old == t.id) {
                            Some(&(_, new)) => new,
                            None => {
                                *next_tuplet += 1;
                                map.push((t.id, *next_tuplet));
                                *next_tuplet
                            }
                        };
                        t.id = id;
                    }
                    heads.push(n == 0);
                    events.push(e);
                }
                i += k;
            }
            None => {
                // 該当セルがない場合はグループ長の単音で埋める
                events.push(single_note(groups[i]));
                heads.push(true);
                i += 1;
            }
        }
    }
    (events, heads)
}

fn single_note(len: R) -> Event {
    for base in [1u8, 2, 4, 8, 16, 32] {
        for dots in 0..=2 {
            let e = Event { dots, ..Event::note(base) };
            if e.duration() == len {
                return e;
            }
        }
    }
    Event::note(4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::levels::levels;

    #[test]
    fn all_levels_generate_valid_measures() {
        for level in levels() {
            for seed in 0..200 {
                let s = generate(&level, seed);
                assert_eq!(s.measures.len(), level.measures);
                for m in &s.measures {
                    assert!(m.is_complete(), "level {} seed {seed}: {:?}", level.id, m);
                }
                assert!(s.onsets().len() >= 2, "level {} seed {seed}", level.id);
                // タイは最後の音符には付かない
                let last = s.measures.last().unwrap().events.last().unwrap();
                assert!(!last.tie);
            }
        }
    }

    #[test]
    fn deterministic() {
        let l = &levels()[4];
        assert_eq!(generate(l, 42), generate(l, 42));
        assert_ne!(generate(l, 42), generate(l, 43));
    }

    #[test]
    fn half_note_only_on_strong_beats() {
        let l = &levels()[0];
        for seed in 0..100 {
            for m in &generate(l, seed).measures {
                for (e, s) in m.events.iter().zip(m.starts()) {
                    if e.base == 2 {
                        assert!(s == R::zero() || s == R::new(1, 2), "{m:?}");
                    }
                }
            }
        }
    }
}
