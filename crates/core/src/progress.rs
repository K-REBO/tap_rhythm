//! 成績の記録と昇格判定。
//!
//! - 毎回の合否は**正確さだけ**（抜け・余分なし、平均ズレが許容内）。テンポは問わない
//! - 目標テンポは自分の実績から決める: そのレベルで最初に合格したテンポの +5%。
//!   目標以上で合格するたびに「そのテンポの +5%」へ上がる
//! - 昇格: 直近 [`RECENT`] 回中 [`PROMOTE_PASSES`] 回合格し、かつその中で1回以上
//!   目標テンポ以上で合格していること（ゆっくり正確に → 少し速くできたら次へ）

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::eval::EvalResult;
use crate::levels::Level;

/// 直近何回の結果で昇格を判定するか
pub const RECENT: usize = 5;
/// 直近 RECENT 回のうち何回合格で昇格するか
pub const PROMOTE_PASSES: usize = 4;
/// 目標テンポ = 合格テンポ × この値
pub const TARGET_RATIO: f64 = 1.05;
/// 目標に対してこれだけ遅くても達成とみなす（BPM）
pub const TEMPO_TOLERANCE: f64 = 1.0;
/// 保存形式の版
pub const VERSION: u32 = 2;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct LevelStats {
    pub attempts: u32,
    pub passes: u32,
    /// 直近の合否（正確さ）
    pub recent: Vec<bool>,
    /// 直近の「目標テンポ以上で合格」
    #[serde(default)]
    pub recent_fast: Vec<bool>,
    /// 合格したときの最高テンポ（四分音符基準）
    pub best_bpm: f64,
    /// 次に目指すテンポ（0 = まだ合格がなく未設定）
    pub target_bpm: f64,
    pub best_err_pct: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Progress {
    #[serde(default)]
    pub version: u32,
    pub current_level: u32,
    pub unlocked: u32,
    pub levels: BTreeMap<u32, LevelStats>,
}

impl Default for Progress {
    fn default() -> Self {
        Progress { version: VERSION, current_level: 1, unlocked: 1, levels: BTreeMap::new() }
    }
}

/// 1回の判定
#[derive(Clone, Debug, PartialEq)]
pub struct Judgement {
    /// 正確さの合否
    pub passed: bool,
    /// 合格し、かつ目標テンポ以上だった
    pub tempo_met: bool,
    /// 判定時の目標テンポ（未設定なら None）
    pub target_bpm: Option<f64>,
    pub reasons: Vec<String>,
}

/// 記録の結果
#[derive(Clone, Debug, PartialEq)]
pub struct RecordOutcome {
    pub promoted: Option<u32>,
    /// 記録後の目標テンポ
    pub next_target_bpm: Option<f64>,
}

/// 昇格条件の進み具合
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PromotionStatus {
    pub passes: usize,
    pub needed: usize,
    pub window: usize,
    pub tempo_met: bool,
}

impl Progress {
    /// 古い保存形式を読み込んだあとに呼ぶ。旧方式の固定目標テンポは捨てる
    pub fn migrate(&mut self) {
        if self.version < 2 {
            for st in self.levels.values_mut() {
                st.target_bpm = 0.0;
                st.recent_fast.clear();
            }
        }
        self.version = VERSION;
    }

    pub fn stats(&self, level: u32) -> LevelStats {
        self.levels.get(&level).cloned().unwrap_or_default()
    }

    pub fn target_bpm(&self, level: &Level) -> Option<f64> {
        let t = self.stats(level.id).target_bpm;
        (t > 0.0).then_some(t)
    }

    pub fn promotion_status(&self, level: &Level) -> PromotionStatus {
        let st = self.stats(level.id);
        PromotionStatus {
            passes: st.recent.iter().filter(|&&p| p).count(),
            needed: PROMOTE_PASSES,
            window: RECENT,
            tempo_met: st.recent_fast.iter().any(|&f| f),
        }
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
        let passed = reasons.is_empty();
        let tempo_met = passed && target.is_some_and(|t| r.bpm() >= t - TEMPO_TOLERANCE);
        Judgement { passed, tempo_met, target_bpm: target, reasons }
    }

    /// 結果を記録する
    pub fn record(&mut self, level: &Level, r: &EvalResult, j: &Judgement, max_level: u32) -> RecordOutcome {
        let st = self.levels.entry(level.id).or_default();
        st.attempts += 1;
        push_recent(&mut st.recent, j.passed);
        push_recent(&mut st.recent_fast, j.tempo_met);
        if j.passed {
            st.passes += 1;
            st.best_bpm = st.best_bpm.max(r.bpm());
            st.best_err_pct = Some(st.best_err_pct.map_or(r.mean_abs_err_pct, |b| b.min(r.mean_abs_err_pct)));
            // 初合格で基準を作り、目標達成ごとに引き上げる
            if st.target_bpm <= 0.0 || j.tempo_met {
                st.target_bpm = (r.bpm() * TARGET_RATIO).round();
            }
        }
        let next_target_bpm = (st.target_bpm > 0.0).then_some(st.target_bpm);
        let promote = st.recent.len() >= RECENT
            && st.recent.iter().filter(|&&p| p).count() >= PROMOTE_PASSES
            && st.recent_fast.iter().any(|&f| f)
            && level.id < max_level;
        let mut promoted = None;
        if promote && self.unlocked <= level.id {
            self.unlocked = level.id + 1;
            self.current_level = level.id + 1;
            promoted = Some(level.id + 1);
        }
        RecordOutcome { promoted, next_target_bpm }
    }
}

fn push_recent(v: &mut Vec<bool>, x: bool) {
    v.push(x);
    if v.len() > RECENT {
        v.remove(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::evaluate;
    use crate::levels::levels;

    /// テンポ bpm で正確に叩いた評価結果
    fn perfect(bpm: f64) -> EvalResult {
        let p = [0.0, 1.0, 2.0, 2.5, 3.0, 4.0];
        let mspq = 60_000.0 / bpm;
        evaluate(&p, &p.map(|x| 100.0 + x * mspq)).unwrap()
    }

    fn sloppy(bpm: f64) -> EvalResult {
        let p = [0.0, 1.0, 2.0, 2.5, 3.0, 4.0];
        let mspq = 60_000.0 / bpm;
        let jitter = [0.0, 0.2, -0.2, 0.2, -0.2, 0.0];
        let t: Vec<f64> = p.iter().zip(jitter).map(|(x, j)| 100.0 + (x + j) * mspq).collect();
        evaluate(&p, &t).unwrap()
    }

    #[test]
    fn slow_but_accurate_passes() {
        let l = &levels()[0];
        let pr = Progress::default();
        let j = pr.judge(l, &perfect(35.0));
        assert!(j.passed);
        assert!(!j.tempo_met); // 目標がまだない
        assert!(!pr.judge(l, &sloppy(35.0)).passed);
    }

    #[test]
    fn target_follows_own_tempo() {
        let l = &levels()[0];
        let mut pr = Progress::default();
        let r = perfect(50.0);
        let j = pr.judge(l, &r);
        let o = pr.record(l, &r, &j, 10);
        assert_eq!(o.next_target_bpm, Some(53.0)); // 50 × 1.05 ≈ 52.5 → 53
        // 目標未達でも合格、目標は据え置き
        let r = perfect(48.0);
        let j = pr.judge(l, &r);
        assert!(j.passed && !j.tempo_met);
        assert_eq!(pr.record(l, &r, &j, 10).next_target_bpm, Some(53.0));
        // 達成すると、そのテンポ基準で上がる
        let r = perfect(56.0);
        let j = pr.judge(l, &r);
        assert!(j.tempo_met);
        assert_eq!(pr.record(l, &r, &j, 10).next_target_bpm, Some(59.0));
    }

    #[test]
    fn promotion_needs_accuracy_and_one_faster_pass() {
        let l = &levels()[0];
        let mut pr = Progress::default();
        // 同じテンポで5回正確に合格しても、速くなっていないので昇格しない
        for _ in 0..5 {
            let r = perfect(50.0);
            let j = pr.judge(l, &r);
            assert_eq!(pr.record(l, &r, &j, 10).promoted, None);
        }
        // 目標（53）以上で1回合格すれば昇格
        let r = perfect(54.0);
        let j = pr.judge(l, &r);
        assert_eq!(pr.record(l, &r, &j, 10).promoted, Some(2));
        assert_eq!(pr.unlocked, 2);
    }

    #[test]
    fn migrates_old_targets() {
        let json = r#"{"current_level":1,"unlocked":1,"levels":{"1":{"attempts":3,"passes":1,"recent":[true],"best_bpm":70.0,"target_bpm":74.0,"best_err_pct":3.0}}}"#;
        let mut pr: Progress = serde_json::from_str(json).unwrap();
        pr.migrate();
        assert_eq!(pr.stats(1).target_bpm, 0.0);
        assert_eq!(pr.version, VERSION);
    }
}
