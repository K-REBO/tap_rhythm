//! 難易度レベルの定義。
//!
//! 譜面は「セル」（拍グループ1つ、または整列した複数グループを埋める短いリズム型）を
//! 重み付きで並べて生成する。セルは [`crate::model::parse_events`] の DSL で書く。

use crate::model::TimeSignature;

#[derive(Clone, Debug)]
pub struct Cell {
    pub src: &'static str,
    pub weight: u32,
}

#[derive(Clone, Debug)]
pub struct Level {
    pub id: u32,
    pub name: &'static str,
    pub description: &'static str,
    /// 使う拍子
    pub meters: Vec<TimeSignature>,
    /// true なら小節ごとに拍子を選び直す（変拍子）
    pub change_meter: bool,
    pub cells: Vec<Cell>,
    /// セル境界でタイを入れる確率
    pub tie_prob: f64,
    pub measures: usize,
    /// 合格に必要な最低テンポ（四分音符基準 BPM）
    pub min_bpm: f64,
    /// 合格に必要な平均ズレの上限（四分音符に対する %）
    pub max_err_pct: f64,
}

fn c(list: &[(&'static str, u32)]) -> Vec<Cell> {
    list.iter().map(|&(src, weight)| Cell { src, weight }).collect()
}

fn ts(n: u32, d: u32) -> TimeSignature {
    TimeSignature::new(n, d)
}

const L1: &[(&str, u32)] = &[("4", 6), ("r4", 2), ("2", 3), ("1", 1)];
const L2: &[(&str, u32)] = &[("8 8", 6), ("r8 8", 2), ("8 r8", 1)];
const L3: &[(&str, u32)] = &[("4. 8", 3), ("8 4 8", 1), ("2.", 1)];
const L4: &[(&str, u32)] = &[("16 16 16 16", 4)];
const L5: &[(&str, u32)] = &[
    ("8 16 16", 3),
    ("16 16 8", 3),
    ("8. 16", 3),
    ("16 8 16", 2),
    ("r16 16 16 16", 1),
    ("r8 16 16", 1),
];
/// 複合拍子（付点四分 = 1 グループ）
const COMPOUND: &[(&str, u32)] = &[
    ("4.", 3),
    ("4 8", 4),
    ("8 8 8", 5),
    ("8 4", 2),
    ("r4 8", 1),
    ("8 r8 8", 1),
    ("r8 8 8", 1),
    ("8. 16 8", 2),
    ("16 16 8 8", 2),
    ("8 16 16 8", 1),
    ("8 8 16 16", 1),
    ("2.", 1),
];
const TRIPLETS: &[(&str, u32)] = &[
    ("3:2[8 8 8]", 5),
    ("3:2[8 r8 8]", 1),
    ("3:2[r8 8 8]", 1),
    ("3:2[4 8]", 2),
    ("3:2[8 4]", 1),
    ("3:2[4 4 4]", 2),
];
const ADVANCED: &[(&str, u32)] = &[
    ("6:4[16 16 16 16 16 16]", 1),
    ("5:4[16 16 16 16 16]", 1),
    ("32 32 16 8", 1),
    ("8. 32 32", 1),
    ("3:2[16 16 16] 8", 1),
    ("2:3[8 8]", 2),
    ("4:3[8 8 8 8]", 1),
];

fn cells(sets: &[&[(&'static str, u32)]]) -> Vec<Cell> {
    sets.iter().flat_map(|s| c(s)).collect()
}

/// 全レベル（易しい順）
pub fn levels() -> Vec<Level> {
    vec![
        Level {
            id: 1,
            name: "四分・二分・全音符",
            description: "4/4 拍子。拍の頭だけを叩く",
            meters: vec![ts(4, 4)],
            change_meter: false,
            cells: cells(&[L1]),
            tie_prob: 0.0,
            measures: 2,
            min_bpm: 60.0,
            max_err_pct: 12.0,
        },
        Level {
            id: 2,
            name: "八分音符",
            description: "八分音符と八分休符（裏拍）",
            meters: vec![ts(4, 4)],
            change_meter: false,
            cells: cells(&[L1, L2]),
            tie_prob: 0.0,
            measures: 2,
            min_bpm: 66.0,
            max_err_pct: 12.0,
        },
        Level {
            id: 3,
            name: "付点とタイ",
            description: "付点四分音符、拍をまたぐ音、タイ",
            meters: vec![ts(4, 4)],
            change_meter: false,
            cells: cells(&[L1, L2, L3]),
            tie_prob: 0.12,
            measures: 2,
            min_bpm: 70.0,
            max_err_pct: 11.0,
        },
        Level {
            id: 4,
            name: "十六分音符",
            description: "4つ割りの十六分音符",
            meters: vec![ts(4, 4), ts(2, 4)],
            change_meter: false,
            cells: cells(&[L1, L2, L3, L4]),
            tie_prob: 0.1,
            measures: 2,
            min_bpm: 60.0,
            max_err_pct: 10.0,
        },
        Level {
            id: 5,
            name: "十六分の組み合わせ",
            description: "八分+十六分、付点八分、シンコペーション",
            meters: vec![ts(4, 4), ts(2, 4)],
            change_meter: false,
            cells: cells(&[L1, L2, L3, L4, L5]),
            tie_prob: 0.2,
            measures: 2,
            min_bpm: 66.0,
            max_err_pct: 10.0,
        },
        Level {
            id: 6,
            name: "拍子の変化",
            description: "2/4・3/4・4/4 が小節ごとに入れ替わる",
            meters: vec![ts(2, 4), ts(3, 4), ts(4, 4)],
            change_meter: true,
            cells: cells(&[L1, L2, L3, L4, L5]),
            tie_prob: 0.2,
            measures: 3,
            min_bpm: 72.0,
            max_err_pct: 10.0,
        },
        Level {
            id: 7,
            name: "複合拍子",
            description: "6/8・9/8・12/8（付点四分が1拍）",
            meters: vec![ts(6, 8), ts(9, 8), ts(12, 8)],
            change_meter: false,
            cells: cells(&[COMPOUND]),
            tie_prob: 0.15,
            measures: 2,
            min_bpm: 75.0,
            max_err_pct: 10.0,
        },
        Level {
            id: 8,
            name: "3連符",
            description: "八分3連・四分3連と2分割の混在",
            meters: vec![ts(2, 4), ts(3, 4), ts(4, 4)],
            change_meter: false,
            cells: cells(&[L1, L2, L3, L4, L5, TRIPLETS]),
            tie_prob: 0.15,
            measures: 2,
            min_bpm: 66.0,
            max_err_pct: 10.0,
        },
        Level {
            id: 9,
            name: "変拍子",
            description: "5/4・5/8・7/8 と拍子の切り替え（2+3, 2+2+3 など）",
            meters: vec![
                ts(5, 4),
                ts(5, 8),
                TimeSignature::with_groups(5, 8, &[3, 2]),
                ts(7, 8),
                TimeSignature::with_groups(7, 8, &[3, 2, 2]),
                ts(3, 8),
                ts(6, 8),
            ],
            change_meter: true,
            cells: cells(&[L1, L2, L3, L4, L5, COMPOUND]),
            tie_prob: 0.12,
            measures: 3,
            min_bpm: 80.0,
            max_err_pct: 10.0,
        },
        Level {
            id: 10,
            name: "総合",
            description: "5連・6連・32分、複合拍子内の2連・4連",
            meters: vec![ts(4, 4), ts(3, 4), ts(6, 8), ts(7, 8), ts(5, 4)],
            change_meter: true,
            cells: cells(&[L1, L2, L3, L4, L5, COMPOUND, TRIPLETS, ADVANCED]),
            tie_prob: 0.15,
            measures: 3,
            min_bpm: 60.0,
            max_err_pct: 8.0,
        },
    ]
}

pub fn level(id: u32) -> Option<Level> {
    levels().into_iter().find(|l| l.id == id)
}
