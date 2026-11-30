// rhythm-core（wasm）の薄いラッパー。成績は localStorage に保存する。
import init, { Trainer, Exercise } from './pkg/rhythm_wasm.js';

export { Trainer, Exercise };

export interface LevelStats {
  attempts: number;
  passes: number;
  recent: boolean[];
  recent_fast: boolean[];
  best_bpm: number;
  target_bpm: number;
  best_err_pct: number | null;
}

export interface PromotionStatus {
  passes: number;
  needed: number;
  window: number;
  tempo_met: boolean;
}

export interface LevelInfo {
  id: number;
  name: string;
  description: string;
  meters: string[];
  max_err_pct: number;
  unlocked: boolean;
  target_bpm: number | null;
  promotion: PromotionStatus;
  stats: LevelStats;
}

export interface Summary {
  evaluated: boolean;
  bpm: number;
  ms_per_quarter: number;
  mean_abs_err_pct: number;
  max_abs_err_pct: number;
  missed: number;
  extra: number;
  drift_pct: number;
  start_ms: number;
  passed: boolean;
  tempo_met: boolean;
  reasons: string[];
  target_bpm: number | null;
  next_target_bpm: number | null;
  promoted: number | null;
  promotion: PromotionStatus;
  notes: { pos_q: number; err_pct: number | null }[];
}

export interface SvgOut {
  svg: string;
  width: number;
  height: number;
}

const STORAGE_KEY = 'tap_rhythm_progress';

function loadProgress(): string | undefined {
  try {
    return localStorage.getItem(STORAGE_KEY) ?? undefined;
  } catch {
    return undefined;
  }
}

export function saveProgress(t: Trainer) {
  try {
    localStorage.setItem(STORAGE_KEY, t.progress_json());
  } catch {
    // プライベートモードなどで保存できなくても練習は続けられる
  }
}

export function clearProgress() {
  try {
    localStorage.removeItem(STORAGE_KEY);
  } catch {
    /* noop */
  }
}

export async function createTrainer(): Promise<Trainer> {
  await init();
  return new Trainer(loadProgress());
}

export function randomSeed(): number {
  return crypto.getRandomValues(new Uint32Array(1))[0];
}

/** 目標テンポ（まだ合格がなければ「なし」） */
export function targetLabel(target: number | null, compound: boolean): string {
  return target == null ? 'なし（まず正確に）' : tempoLabel(target, compound);
}

/** 複合拍子なら付点四分基準で表示 */
export function tempoLabel(bpmQuarter: number, compound: boolean): string {
  return compound ? `♩.=${Math.round(bpmQuarter / 1.5)}` : `♩=${Math.round(bpmQuarter)}`;
}

/** 推定した1拍の長さから、自動で終了するまでの無入力時間 (ms) */
export function idleLimit(taps: number[], done: boolean): number {
  if (!done) return 3000;
  const d = taps.slice(1).map((t, i) => t - taps[i]).sort((a, b) => a - b);
  const beat = d.length ? d[Math.floor(d.length / 2)] : 600;
  return Math.min(2000, Math.max(700, beat * 1.5));
}
