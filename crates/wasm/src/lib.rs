//! rhythm-core を web から使うための wasm-bindgen ラッパー。
//!
//! 成績（Progress）は JSON 文字列で受け渡しし、保存は JS 側（localStorage）で行う。

use rhythm_core::eval::{evaluate, EvalResult};
use rhythm_core::generate::generate;
use rhythm_core::levels::{levels, Level};
use rhythm_core::model::Score;
use rhythm_core::progress::{LevelStats, Progress, PromotionStatus};
use rhythm_core::render::svg::{fit_layout, render_svg, SvgOptions};
use serde::Serialize;
use wasm_bindgen::prelude::*;

fn to_js<T: Serialize>(v: &T) -> Result<JsValue, JsError> {
    v.serialize(&serde_wasm_bindgen::Serializer::json_compatible()).map_err(|e| JsError::new(&e.to_string()))
}

#[derive(Serialize)]
struct LevelInfo {
    id: u32,
    name: &'static str,
    description: &'static str,
    meters: Vec<String>,
    max_err_pct: f64,
    unlocked: bool,
    target_bpm: Option<f64>,
    promotion: PromotionStatus,
    stats: LevelStats,
}

#[derive(Serialize)]
struct SvgOut {
    svg: String,
    width: f64,
    height: f64,
}

#[derive(Serialize)]
struct NoteOut {
    pos_q: f64,
    err_pct: Option<f64>,
}

#[derive(Serialize)]
struct Summary {
    evaluated: bool,
    bpm: f64,
    ms_per_quarter: f64,
    mean_abs_err_pct: f64,
    max_abs_err_pct: f64,
    missed: usize,
    extra: usize,
    drift_pct: f64,
    start_ms: f64,
    passed: bool,
    tempo_met: bool,
    reasons: Vec<String>,
    target_bpm: Option<f64>,
    next_target_bpm: Option<f64>,
    promoted: Option<u32>,
    promotion: PromotionStatus,
    notes: Vec<NoteOut>,
}

/// 1問分の譜面と、その評価結果
#[wasm_bindgen]
pub struct Exercise {
    level: Level,
    seed: u32,
    score: Score,
    result: Option<EvalResult>,
}

#[wasm_bindgen]
impl Exercise {
    #[wasm_bindgen(getter)]
    pub fn level_id(&self) -> u32 {
        self.level.id
    }

    #[wasm_bindgen(getter)]
    pub fn seed(&self) -> u32 {
        self.seed
    }

    /// 打鍵すべき位置（四分音符単位）
    pub fn onsets(&self) -> Vec<f64> {
        self.score.onset_quarters()
    }

    /// 1小節目が複合拍子か（テンポ表示を付点四分にするため）
    #[wasm_bindgen(getter)]
    pub fn compound(&self) -> bool {
        self.score.measures.first().is_some_and(|m| m.ts.is_compound())
    }

    /// 表示領域 (px) に収まる SVG。評価済みならフィードバック付き。
    /// 戻り値: { svg, width, height }（width/height は表示サイズ px）
    pub fn svg(&self, max_w: f64, max_h: f64, max_sp: f64) -> Result<JsValue, JsError> {
        let (per, scale) = fit_layout(&self.score, max_w, max_h, max_sp);
        let (svg, w, h) = render_svg(
            &self.score,
            &SvgOptions { measures_per_system: per, feedback: self.result.as_ref(), background: false },
        );
        to_js(&SvgOut { svg, width: w * scale, height: h * scale })
    }
}

#[wasm_bindgen]
pub struct Trainer {
    progress: Progress,
    levels: Vec<Level>,
}

#[wasm_bindgen]
impl Trainer {
    /// 保存済みの成績 JSON（なければ null）から作る
    #[wasm_bindgen(constructor)]
    pub fn new(progress_json: Option<String>) -> Trainer {
        let mut progress =
            progress_json.and_then(|s| serde_json::from_str::<Progress>(&s).ok()).unwrap_or_default();
        progress.migrate();
        Trainer { progress, levels: levels() }
    }

    pub fn progress_json(&self) -> String {
        serde_json::to_string(&self.progress).unwrap_or_default()
    }

    #[wasm_bindgen(getter)]
    pub fn current_level(&self) -> u32 {
        self.progress.current_level
    }

    pub fn levels(&self) -> Result<JsValue, JsError> {
        let out: Vec<LevelInfo> = self
            .levels
            .iter()
            .map(|l| LevelInfo {
                id: l.id,
                name: l.name,
                description: l.description,
                meters: l.meters.iter().map(|m| m.label()).collect(),
                max_err_pct: l.max_err_pct,
                unlocked: l.id <= self.progress.unlocked,
                target_bpm: self.progress.target_bpm(l),
                promotion: self.progress.promotion_status(l),
                stats: self.progress.stats(l.id),
            })
            .collect();
        to_js(&out)
    }

    pub fn new_exercise(&mut self, level_id: u32, seed: u32) -> Result<Exercise, JsError> {
        let level = self.levels.iter().find(|l| l.id == level_id).cloned().ok_or_else(|| JsError::new("no such level"))?;
        if level.id <= self.progress.unlocked {
            self.progress.current_level = level.id;
        }
        let score = generate(&level, seed as u64);
        Ok(Exercise { level, seed, score, result: None })
    }

    /// タップ時刻（譜面表示からの ms）を評価して記録する
    pub fn submit(&mut self, ex: &mut Exercise, taps: Vec<f64>) -> Result<JsValue, JsError> {
        let r = evaluate(&ex.score.onset_quarters(), &taps);
        let target = self.progress.target_bpm(&ex.level);
        let summary = match &r {
            None => Summary {
                evaluated: false,
                bpm: 0.0,
                ms_per_quarter: 0.0,
                mean_abs_err_pct: 0.0,
                max_abs_err_pct: 0.0,
                missed: 0,
                extra: 0,
                drift_pct: 0.0,
                start_ms: 0.0,
                passed: false,
                tempo_met: false,
                reasons: vec!["タップが少なすぎて評価できません（2回以上必要）".into()],
                target_bpm: target,
                next_target_bpm: target,
                promoted: None,
                promotion: self.progress.promotion_status(&ex.level),
                notes: vec![],
            },
            Some(r) => {
                let j = self.progress.judge(&ex.level, r);
                let max = self.levels.last().map_or(1, |l| l.id);
                let o = self.progress.record(&ex.level, r, &j, max);
                Summary {
                    evaluated: true,
                    bpm: r.bpm(),
                    ms_per_quarter: r.ms_per_quarter,
                    mean_abs_err_pct: r.mean_abs_err_pct,
                    max_abs_err_pct: r.max_abs_err_pct,
                    missed: r.missed,
                    extra: r.extra.len(),
                    drift_pct: r.drift_pct,
                    start_ms: r.start_ms,
                    passed: j.passed,
                    tempo_met: j.tempo_met,
                    reasons: j.reasons,
                    target_bpm: j.target_bpm,
                    next_target_bpm: o.next_target_bpm,
                    promoted: o.promoted,
                    promotion: self.progress.promotion_status(&ex.level),
                    notes: r.notes.iter().map(|n| NoteOut { pos_q: n.pos_q, err_pct: n.err_pct() }).collect(),
                }
            }
        };
        ex.result = r;
        to_js(&summary)
    }
}
