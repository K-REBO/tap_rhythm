//! 成績の記録と昇格判定。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::eval::EvalResult;
use crate::levels::Level;

/// 直近何回の結果で昇格を判定するか
pub const RECENT: usize = 5;
/// 直近 RECENT 回のうち何回合格で昇格するか
pub const PROMOTE_PASSES: usize = 4;
/// 合格ごとに目標テンポをどれだけ上げるか
pub const BPM_STEP: f64 = 4.0;
/// レベル内で目標テンポを最低テンポからどこまで上げるか
pub const BPM_RANGE: f64 = 40.0;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct LevelStats {
    pub attempts: u32,
    pub passes: u32,
    pub recent: Vec<bool>,
    pub best_bpm: f64,
    /// このレベルで次に要求するテンポ（0 = 未設定 → レベルの最低テンポ）
    pub target_bpm: f64,
    pub best_err_pct: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Progress {
    pub current_level: u32,
    pub unlocked: u32,
    pub levels: BTreeMap<u32, LevelStats>,
}

impl Default for Progress {
    fn default() -> Self {
        Progress { current_level: 1, unlocked: 1, levels: BTreeMap::new() }
    }
}

/// 1回の判定
#[derive(Clone, Debug, PartialEq)]
pub struct Judgement {
    pub passed: bool,
    pub target_bpm: f64,
    pub reasons: Vec<String>,
}

impl Progress {
    pub fn stats(&self, level: u32) -> LevelStats {
        self.levels.get(&level).cloned().unwrap_or_default()
    }

    pub fn target_bpm(&self, level: &Level) -> f64 {
        let t = self.stats(level.id).target_bpm;
        if t <= 0.0 { level.min_bpm } else { t }
    }

    /// 評価結果を合否判定する（記録はしない）
    pub fn judge(&self, level: &Level, r: &EvalResult) -> Judgement {
        let target = self.target_bpm(level);
        let mut reasons = Vec::new();
        if r.missed > 0 {
            reasons.push(format!("抜け {} 個", r.missed));
        }
        if !r.extra.is_empty() {
            reasons.push(format!("余分なタップ {} 個", r.extra.len()));
        }
        if r.mean_abs_err_pct > level.max_err_pct {
            reasons.push(format!("平均ズレ {:.1}% > {:.0}%", r.mean_abs_err_pct, level.max_err_pct));
        }
        // わずかなテンポ不足は許す
        if r.bpm() < target - 2.0 {
            reasons.push(format!("テンポ ♩={:.0} < 目標 {:.0}", r.bpm(), target));
        }
        Judgement { passed: reasons.is_empty(), target_bpm: target, reasons }
    }

    /// 結果を記録する。昇格したら新しいレベル番号を返す。
    pub fn record(&mut self, level: &Level, r: &EvalResult, j: &Judgement, max_level: u32) -> Option<u32> {
        let target = self.target_bpm(level);
        let st = self.levels.entry(level.id).or_default();
        st.attempts += 1;
        st.recent.push(j.passed);
        if st.recent.len() > RECENT {
            st.recent.remove(0);
        }
        if j.passed {
            st.passes += 1;
            st.best_bpm = st.best_bpm.max(r.bpm());
            st.best_err_pct = Some(st.best_err_pct.map_or(r.mean_abs_err_pct, |b| b.min(r.mean_abs_err_pct)));
            st.target_bpm = (target + BPM_STEP).min(level.min_bpm + BPM_RANGE);
        } else {
            st.target_bpm = target;
        }
        let promote = st.recent.len() >= RECENT
            && st.recent.iter().filter(|&&p| p).count() >= PROMOTE_PASSES
            && level.id < max_level;
        if promote && self.unlocked <= level.id {
            self.unlocked = level.id + 1;
            self.current_level = level.id + 1;
            return Some(level.id + 1);
        }
        None
    }
}
