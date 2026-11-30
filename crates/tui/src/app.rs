//! 画面遷移と練習ロジック（描画は view.rs）。

use std::path::PathBuf;
use std::time::Instant;

use rhythm_core::eval::{evaluate, EvalResult};
use rhythm_core::generate::generate;
use rhythm_core::levels::{levels, Level};
use rhythm_core::model::Score;
use rhythm_core::progress::{Judgement, Progress};
use rhythm_core::render::text::TextMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    Notation,
    Grid,
    Image,
}

impl ViewMode {
    pub fn next(self, image_available: bool) -> Self {
        match self {
            ViewMode::Notation => ViewMode::Grid,
            ViewMode::Grid if image_available => ViewMode::Image,
            _ => ViewMode::Notation,
        }
    }

    pub fn text_mode(self) -> TextMode {
        match self {
            ViewMode::Grid => TextMode::Grid,
            _ => TextMode::Notation,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ViewMode::Notation => "記譜",
            ViewMode::Grid => "グリッド",
            ViewMode::Image => "画像",
        }
    }
}

pub struct Exercise {
    pub level: Level,
    pub seed: u64,
    pub score: Score,
    pub onsets_q: Vec<f64>,
    /// 譜面を表示した時刻（最初の描画後に設定）
    pub shown_at: Option<Instant>,
    /// 表示時刻からの経過 ms
    pub taps: Vec<f64>,
    pub last_tap: Option<Instant>,
}

pub struct Outcome {
    pub result: Option<EvalResult>,
    pub judgement: Option<Judgement>,
    pub promoted: Option<u32>,
    pub next_target_bpm: Option<f64>,
}

pub enum Screen {
    Menu { cursor: usize },
    Play(Exercise),
    Result(Exercise, Outcome),
}

pub struct App {
    pub levels: Vec<Level>,
    pub progress: Progress,
    pub screen: Screen,
    pub view: ViewMode,
    pub image_available: bool,
    pub image_protocol: &'static str,
    pub quit: bool,
    pub message: Option<String>,
    save_path: Option<PathBuf>,
    seed_override: Option<u64>,
    seed_counter: u64,
}

impl App {
    pub fn new(save_path: Option<PathBuf>, start_level: Option<u32>, seed: Option<u64>, view: ViewMode, image_available: bool) -> Self {
        let progress = save_path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<Progress>(&s).ok())
            .unwrap_or_default();
        let mut progress = progress;
        progress.migrate();
        let levels = levels();
        let cursor = (progress.current_level.max(1) as usize - 1).min(levels.len() - 1);
        let seed_counter = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1);
        let mut app = App {
            levels,
            progress,
            screen: Screen::Menu { cursor },
            view,
            image_available,
            image_protocol: "",
            quit: false,
            message: None,
            save_path,
            seed_override: seed,
            seed_counter,
        };
        if let Some(l) = start_level {
            app.start(l);
        }
        app
    }

    pub fn level(&self, id: u32) -> Option<&Level> {
        self.levels.iter().find(|l| l.id == id)
    }

    pub fn is_unlocked(&self, id: u32) -> bool {
        id <= self.progress.unlocked
    }

    fn next_seed(&mut self) -> u64 {
        if let Some(s) = self.seed_override.take() {
            return s;
        }
        self.seed_counter = self.seed_counter.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.seed_counter
    }

    pub fn start(&mut self, level_id: u32) {
        let seed = self.next_seed();
        self.start_with(level_id, seed);
    }

    pub fn start_with(&mut self, level_id: u32, seed: u64) {
        let Some(level) = self.level(level_id).cloned() else { return };
        let score = generate(&level, seed);
        let onsets_q = score.onset_quarters();
        self.message = None;
        self.screen = Screen::Play(Exercise {
            level,
            seed,
            score,
            onsets_q,
            shown_at: None,
            taps: Vec::new(),
            last_tap: None,
        });
    }

    /// 描画直後に呼ぶ。譜面を初めて表示した時刻を記録する
    pub fn after_draw(&mut self) {
        if let Screen::Play(ex) = &mut self.screen
            && ex.shown_at.is_none() {
                ex.shown_at = Some(Instant::now());
            }
    }

    pub fn tap(&mut self, at: Instant) {
        if let Screen::Play(ex) = &mut self.screen {
            let Some(shown) = ex.shown_at else { return };
            if at < shown {
                return;
            }
            ex.taps.push((at - shown).as_secs_f64() * 1000.0);
            ex.last_tap = Some(at);
        }
    }

    /// 一定時間打鍵がなければ自動で終了する
    pub fn tick(&mut self, now: Instant) {
        let Screen::Play(ex) = &self.screen else { return };
        let Some(last) = ex.last_tap else { return };
        let idle = (now - last).as_millis() as f64;
        let done = ex.taps.len() >= ex.onsets_q.len();
        // 打鍵間隔の中央値から1拍の長さをざっくり見積もる
        let beat = median_ioi(&ex.taps).unwrap_or(600.0);
        let limit = if done { (beat * 1.5).clamp(700.0, 2000.0) } else { 3000.0 };
        if ex.taps.len() >= 2 && idle > limit {
            self.finish();
        }
    }

    pub fn finish(&mut self) {
        let screen = std::mem::replace(&mut self.screen, Screen::Menu { cursor: 0 });
        let Screen::Play(ex) = screen else {
            self.screen = screen;
            return;
        };
        let result = evaluate(&ex.onsets_q, &ex.taps);
        let (judgement, promoted, next_target_bpm) = match &result {
            Some(r) => {
                let j = self.progress.judge(&ex.level, r);
                let max = self.levels.last().map_or(1, |l| l.id);
                let o = self.progress.record(&ex.level, r, &j, max);
                (Some(j), o.promoted, o.next_target_bpm)
            }
            None => (None, None, self.progress.target_bpm(&ex.level)),
        };
        self.save();
        self.screen = Screen::Result(ex, Outcome { result, judgement, promoted, next_target_bpm });
    }

    pub fn retry(&mut self) {
        let (id, seed) = match &self.screen {
            Screen::Result(ex, _) | Screen::Play(ex) => (ex.level.id, ex.seed),
            _ => return,
        };
        self.start_with(id, seed);
    }

    pub fn next(&mut self) {
        let id = match &self.screen {
            Screen::Result(ex, out) => out.promoted.unwrap_or(ex.level.id),
            Screen::Play(ex) => ex.level.id,
            _ => return,
        };
        self.start(id);
    }

    pub fn back_to_menu(&mut self) {
        let cursor = match &self.screen {
            Screen::Result(ex, out) => out.promoted.unwrap_or(ex.level.id),
            Screen::Play(ex) => ex.level.id,
            Screen::Menu { cursor } => *cursor as u32 + 1,
        };
        self.screen = Screen::Menu { cursor: cursor.saturating_sub(1) as usize };
    }

    pub fn menu_move(&mut self, delta: i32) {
        if let Screen::Menu { cursor } = &mut self.screen {
            let n = self.levels.len() as i32;
            *cursor = ((*cursor as i32 + delta).rem_euclid(n)) as usize;
        }
    }

    pub fn menu_select(&mut self) {
        if let Screen::Menu { cursor } = self.screen {
            let id = self.levels[cursor].id;
            if self.is_unlocked(id) {
                self.progress.current_level = id;
                self.start(id);
            } else {
                self.message = Some(format!("Lv{id} はまだロックされています（前のレベルで直近5回中4回合格＋目標テンポを1回達成）"));
            }
        }
    }

    pub fn toggle_view(&mut self) {
        self.view = self.view.next(self.image_available);
    }

    fn save(&mut self) {
        let Some(p) = &self.save_path else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match serde_json::to_string_pretty(&self.progress) {
            Ok(s) => {
                if let Err(e) = std::fs::write(p, s) {
                    self.message = Some(format!("保存に失敗: {e}"));
                }
            }
            Err(e) => self.message = Some(format!("保存に失敗: {e}")),
        }
    }
}

fn median_ioi(taps: &[f64]) -> Option<f64> {
    if taps.len() < 2 {
        return None;
    }
    let mut d: Vec<f64> = taps.windows(2).map(|w| w[1] - w[0]).collect();
    d.sort_by(|a, b| a.total_cmp(b));
    Some(d[d.len() / 2])
}
