//! タップの評価。
//!
//! 音のない環境では外部メトロノームと同期できないため、絶対的な「正しい時刻」は存在しない。
//! そこでタップ時刻 `t` を期待位置 `p`（四分音符単位）に直線 `t ≈ a + b·p` で当てはめ、
//! - `b` … ユーザ自身のテンポ（ms / 四分音符）
//! - `a` … 1小節目の頭を「いつ打ち始めたつもりか」
//! - 残差 / `b` … 各音のズレ（四分音符に対する割合）
//!
//! を推定する。ミスタッチ（抜け・余分）は動的計画法で対応付け、回帰は Huber 重みで
//! ロバストにする。対応付けと回帰を交互に繰り返して収束させる。

/// 対応付けで「抜け」「余分」1つあたりのコスト（四分音符単位）
const SKIP_COST: f64 = 0.3;
/// これ以上ズレたタップは対応付けない（四分音符単位）
const MATCH_WINDOW: f64 = 0.6;
/// Huber 損失の閾値（四分音符単位）
const HUBER_DELTA: f64 = 0.08;
/// 妥当なテンポの範囲（ms / 四分音符）: 20〜400 BPM
const MIN_MS_PER_Q: f64 = 150.0;
const MAX_MS_PER_Q: f64 = 3000.0;

#[derive(Clone, Debug, PartialEq)]
pub struct NoteResult {
    /// 期待位置（四分音符単位）
    pub pos_q: f64,
    /// 対応したタップの番号
    pub tap: Option<usize>,
    /// ズレ（四分音符単位、負=早い、正=遅い）
    pub err_q: Option<f64>,
}

impl NoteResult {
    /// ズレを四分音符に対する % で
    pub fn err_pct(&self) -> Option<f64> {
        self.err_q.map(|e| e * 100.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExtraTap {
    pub tap: usize,
    /// 推定テンポで換算した位置（四分音符単位）
    pub pos_q: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EvalResult {
    /// 推定テンポ（ms / 四分音符）
    pub ms_per_quarter: f64,
    /// 曲頭（位置0）の推定時刻。タップ時刻を譜面表示時刻基準で渡せば「読み始めるまでの時間」になる
    pub start_ms: f64,
    pub notes: Vec<NoteResult>,
    pub extra: Vec<ExtraTap>,
    pub missed: usize,
    /// 対応した音のズレの絶対値平均（四分音符に対する %）
    pub mean_abs_err_pct: f64,
    pub max_abs_err_pct: f64,
    /// 系統的なズレ（正=全体に遅れ気味=もたり、負=突っ込み気味）。直線当てはめの性質上ほぼ0
    pub mean_signed_err_pct: f64,
    /// 曲の最初と最後のテンポ変化率（%）。正=遅くなった、負=速くなった（走った）
    pub drift_pct: f64,
}

impl EvalResult {
    /// 四分音符基準の BPM
    pub fn bpm(&self) -> f64 {
        60_000.0 / self.ms_per_quarter
    }

    /// 位置（四分音符単位）に対応する推定時刻
    pub fn time_at(&self, pos_q: f64) -> f64 {
        self.start_ms + self.ms_per_quarter * pos_q
    }

    /// 時刻を推定テンポで位置（四分音符単位）に換算
    pub fn pos_of(&self, t_ms: f64) -> f64 {
        (t_ms - self.start_ms) / self.ms_per_quarter
    }

    pub fn matched(&self) -> usize {
        self.notes.iter().filter(|n| n.tap.is_some()).count()
    }
}

/// 期待位置 `expected_q`（四分音符単位、昇順）とタップ時刻 `taps_ms`（昇順）から評価する。
/// 推定に必要な2点が得られない場合は `None`。
pub fn evaluate(expected_q: &[f64], taps_ms: &[f64]) -> Option<EvalResult> {
    if expected_q.len() < 2 || taps_ms.len() < 2 {
        return None;
    }

    let mut best: Option<(f64, usize, Fit, Vec<Option<usize>>)> = None;
    for init in initial_guesses(expected_q, taps_ms) {
        let Some((fit, assign, cost)) = refine(expected_q, taps_ms, init) else { continue };
        let matched = assign.iter().filter(|a| a.is_some()).count();
        let better = match &best {
            None => true,
            Some((c, m, _, _)) => cost < *c - 1e-9 || ((cost - *c).abs() <= 1e-9 && matched > *m),
        };
        if better {
            best = Some((cost, matched, fit, assign));
        }
    }
    let (_, _, fit, assign) = best?;
    Some(build_result(expected_q, taps_ms, fit, &assign))
}

#[derive(Clone, Copy, Debug)]
struct Fit {
    a: f64,
    b: f64,
}

impl Fit {
    fn residual_q(&self, p: f64, t: f64) -> f64 {
        (t - self.a) / self.b - p
    }

    fn plausible(&self) -> bool {
        self.b.is_finite() && self.a.is_finite() && (MIN_MS_PER_Q..=MAX_MS_PER_Q).contains(&self.b)
    }
}

/// 初期テンポ候補。先頭・末尾付近の対応の組み合わせから直線を作る。
fn initial_guesses(p: &[f64], t: &[f64]) -> Vec<Fit> {
    let mut out = Vec::new();
    if p.len() == t.len() {
        let pairs: Vec<(f64, f64)> = p.iter().copied().zip(t.iter().copied()).collect();
        if let Some(f) = wls(&pairs, &vec![1.0; pairs.len()]) {
            out.push(f);
        }
    }
    let n = p.len();
    let m = t.len();
    let heads = |len: usize| 0..len.min(3);
    let tails = |len: usize| len.saturating_sub(3)..len;
    for i0 in heads(n) {
        for j0 in heads(m) {
            for i1 in tails(n) {
                for j1 in tails(m) {
                    if p[i1] <= p[i0] || t[j1] <= t[j0] {
                        continue;
                    }
                    let b = (t[j1] - t[j0]) / (p[i1] - p[i0]);
                    out.push(Fit { a: t[j0] - b * p[i0], b });
                }
            }
        }
    }
    out.retain(|f| f.plausible());
    out
}

/// 対応付けと Huber 回帰を交互に繰り返す。
fn refine(p: &[f64], t: &[f64], init: Fit) -> Option<(Fit, Vec<Option<usize>>, f64)> {
    let mut fit = init;
    let mut assign = Vec::new();
    let mut cost = f64::INFINITY;
    for _ in 0..8 {
        let (new_assign, _) = align(p, t, fit);
        let pairs: Vec<(f64, f64)> =
            new_assign.iter().enumerate().filter_map(|(i, j)| j.map(|j| (p[i], t[j]))).collect();
        if pairs.len() < 2 {
            break;
        }
        let new_fit = huber_fit(&pairs, fit)?;
        if !new_fit.plausible() {
            break;
        }
        let converged = new_assign == assign
            && (new_fit.b - fit.b).abs() < 1e-6 * fit.b
            && (new_fit.a - fit.a).abs() < 1e-3;
        fit = new_fit;
        assign = new_assign;
        if converged {
            break;
        }
    }
    if assign.is_empty() {
        return None;
    }
    // 最終的な fit で再度対応付けしてコストを確定
    let (final_assign, c) = align(p, t, fit);
    if final_assign.iter().filter(|a| a.is_some()).count() >= 2 {
        assign = final_assign;
        cost = c;
    }
    cost.is_finite().then_some((fit, assign, cost))
}

/// 動的計画法（編集距離型）で期待位置とタップを対応付ける。
/// 戻り値: 期待位置ごとの対応タップ番号、総コスト
fn align(p: &[f64], t: &[f64], fit: Fit) -> (Vec<Option<usize>>, f64) {
    let n = p.len();
    let m = t.len();
    let w = m + 1;
    let mut dp = vec![f64::INFINITY; (n + 1) * w];
    // 0 = match, 1 = 期待位置をスキップ(抜け), 2 = タップをスキップ(余分)
    let mut back = vec![0u8; (n + 1) * w];
    dp[0] = 0.0;
    for i in 0..=n {
        for j in 0..=m {
            let cur = dp[i * w + j];
            if !cur.is_finite() {
                continue;
            }
            if i < n && j < m {
                let r = fit.residual_q(p[i], t[j]).abs();
                if r < MATCH_WINDOW {
                    let k = (i + 1) * w + j + 1;
                    if cur + r < dp[k] {
                        dp[k] = cur + r;
                        back[k] = 0;
                    }
                }
            }
            if i < n {
                let k = (i + 1) * w + j;
                if cur + SKIP_COST < dp[k] {
                    dp[k] = cur + SKIP_COST;
                    back[k] = 1;
                }
            }
            if j < m {
                let k = i * w + j + 1;
                if cur + SKIP_COST < dp[k] {
                    dp[k] = cur + SKIP_COST;
                    back[k] = 2;
                }
            }
        }
    }
    let mut assign = vec![None; n];
    let (mut i, mut j) = (n, m);
    while i > 0 || j > 0 {
        match back[i * w + j] {
            0 => {
                assign[i - 1] = Some(j - 1);
                i -= 1;
                j -= 1;
            }
            1 => i -= 1,
            _ => j -= 1,
        }
    }
    (assign, dp[n * w + m])
}

/// 重み付き最小二乗で t = a + b p
fn wls(pairs: &[(f64, f64)], w: &[f64]) -> Option<Fit> {
    let (mut sw, mut sp, mut st, mut spp, mut spt) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (&(p, t), &w) in pairs.iter().zip(w) {
        sw += w;
        sp += w * p;
        st += w * t;
        spp += w * p * p;
        spt += w * p * t;
    }
    let den = sw * spp - sp * sp;
    if den.abs() < 1e-12 || sw <= 0.0 {
        return None;
    }
    let b = (sw * spt - sp * st) / den;
    let a = (st - b * sp) / sw;
    Some(Fit { a, b })
}

/// IRLS による Huber 回帰
fn huber_fit(pairs: &[(f64, f64)], init: Fit) -> Option<Fit> {
    let mut fit = wls(pairs, &vec![1.0; pairs.len()]).unwrap_or(init);
    for _ in 0..6 {
        let w: Vec<f64> = pairs
            .iter()
            .map(|&(p, t)| {
                let r = fit.residual_q(p, t).abs();
                if r <= HUBER_DELTA { 1.0 } else { HUBER_DELTA / r }
            })
            .collect();
        fit = wls(pairs, &w)?;
    }
    Some(fit)
}

/// t = c0 + c1 p + c2 p² の最小二乗（テンポの変化を見る）
fn quad_fit(pairs: &[(f64, f64)], w: &[f64]) -> Option<[f64; 3]> {
    if pairs.len() < 6 {
        return None;
    }
    // 重み付き正規方程式 3x3
    let mut s = [0.0f64; 5];
    let mut r = [0.0f64; 3];
    for (&(p, t), &w) in pairs.iter().zip(w) {
        let mut pk = w;
        for (k, sk) in s.iter_mut().enumerate() {
            *sk += pk;
            if k < 3 {
                r[k] += pk * t;
            }
            pk *= p;
        }
    }
    let m = [[s[0], s[1], s[2]], [s[1], s[2], s[3]], [s[2], s[3], s[4]]];
    solve3(m, r)
}

/// 外れ値に強い二次当てはめ（重み = (δ/|r|)²）
fn robust_quad_fit(pairs: &[(f64, f64)], b: f64) -> Option<[f64; 3]> {
    let mut w = vec![1.0; pairs.len()];
    let mut c = quad_fit(pairs, &w)?;
    for _ in 0..6 {
        for (wi, &(p, t)) in w.iter_mut().zip(pairs) {
            let r = ((t - (c[0] + c[1] * p + c[2] * p * p)) / b).abs();
            *wi = if r <= HUBER_DELTA { 1.0 } else { (HUBER_DELTA / r).powi(2) };
        }
        c = quad_fit(pairs, &w)?;
    }
    Some(c)
}

fn solve3(m: [[f64; 3]; 3], r: [f64; 3]) -> Option<[f64; 3]> {
    let det = |m: &[[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det(&m);
    if d.abs() < 1e-9 {
        return None;
    }
    let mut out = [0.0; 3];
    for (k, o) in out.iter_mut().enumerate() {
        let mut mk = m;
        for row in 0..3 {
            mk[row][k] = r[row];
        }
        *o = det(&mk) / d;
    }
    Some(out)
}

fn build_result(p: &[f64], t: &[f64], fit: Fit, assign: &[Option<usize>]) -> EvalResult {
    let notes: Vec<NoteResult> = p
        .iter()
        .zip(assign)
        .map(|(&pos_q, &tap)| NoteResult { pos_q, tap, err_q: tap.map(|j| fit.residual_q(pos_q, t[j])) })
        .collect();
    let used: Vec<bool> = {
        let mut u = vec![false; t.len()];
        for j in assign.iter().flatten() {
            u[*j] = true;
        }
        u
    };
    let extra: Vec<ExtraTap> = t
        .iter()
        .enumerate()
        .filter(|(j, _)| !used[*j])
        .map(|(j, &tj)| ExtraTap { tap: j, pos_q: (tj - fit.a) / fit.b })
        .collect();
    let errs: Vec<f64> = notes.iter().filter_map(|n| n.err_q).map(|e| e * 100.0).collect();
    let k = errs.len().max(1) as f64;
    let mean_abs = errs.iter().map(|e| e.abs()).sum::<f64>() / k;
    let max_abs = errs.iter().fold(0.0f64, |a, e| a.max(e.abs()));
    let mean_signed = errs.iter().sum::<f64>() / k;

    let pairs: Vec<(f64, f64)> =
        assign.iter().enumerate().filter_map(|(i, j)| j.map(|j| (p[i], t[j]))).collect();
    let drift_pct = match (robust_quad_fit(&pairs, fit.b), pairs.first(), pairs.last()) {
        (Some([_, c1, c2]), Some(&(p0, _)), Some(&(p1, _))) if p1 > p0 => {
            let local = |p: f64| c1 + 2.0 * c2 * p;
            let (s, e) = (local(p0), local(p1));
            if s > 0.0 { (e - s) / s * 100.0 } else { 0.0 }
        }
        _ => 0.0,
    };

    EvalResult {
        ms_per_quarter: fit.b,
        start_ms: fit.a,
        missed: notes.iter().filter(|n| n.tap.is_none()).count(),
        notes,
        extra,
        mean_abs_err_pct: mean_abs,
        max_abs_err_pct: max_abs,
        mean_signed_err_pct: mean_signed,
        drift_pct,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATTERN: [f64; 10] = [0.0, 1.0, 1.5, 2.0, 3.0, 4.0, 4.5, 4.75, 5.0, 7.0];

    fn taps(p: &[f64], start: f64, mspq: f64) -> Vec<f64> {
        p.iter().map(|&x| start + mspq * x).collect()
    }

    /// 決定的な疑似ノイズ（-1..1）
    fn noise(i: usize) -> f64 {
        let x = ((i as f64 + 1.0) * 12.9898).sin() * 43758.5453;
        (x - x.floor()) * 2.0 - 1.0
    }

    #[test]
    fn perfect_taps() {
        let r = evaluate(&PATTERN, &taps(&PATTERN, 800.0, 600.0)).unwrap();
        assert!((r.bpm() - 100.0).abs() < 1e-6);
        assert!((r.start_ms - 800.0).abs() < 1e-6);
        assert!(r.mean_abs_err_pct < 1e-6);
        assert_eq!(r.missed, 0);
        assert!(r.extra.is_empty());
    }

    #[test]
    fn any_tempo_is_accepted() {
        for mspq in [250.0, 400.0, 1200.0] {
            let r = evaluate(&PATTERN, &taps(&PATTERN, 300.0, mspq)).unwrap();
            assert!((r.ms_per_quarter - mspq).abs() < 1e-6);
            assert!(r.mean_abs_err_pct < 1e-6);
        }
    }

    #[test]
    fn noisy_taps() {
        let mut t = taps(&PATTERN, 500.0, 500.0);
        for (i, x) in t.iter_mut().enumerate() {
            *x += noise(i) * 20.0; // ±20ms = ±4%
        }
        let r = evaluate(&PATTERN, &t).unwrap();
        assert!((r.bpm() - 120.0).abs() < 3.0, "bpm {}", r.bpm());
        assert!(r.mean_abs_err_pct < 5.0);
        assert_eq!(r.missed, 0);
    }

    #[test]
    fn detects_single_bad_note() {
        let mut t = taps(&PATTERN, 500.0, 500.0);
        t[4] += 100.0; // 20% 遅れ
        let r = evaluate(&PATTERN, &t).unwrap();
        // ロバスト回帰なので他の音は歪まない
        assert!((r.bpm() - 120.0).abs() < 1.0);
        let e = r.notes[4].err_pct().unwrap();
        assert!((e - 20.0).abs() < 2.0, "err {e}");
        assert!(r.notes[3].err_pct().unwrap().abs() < 2.0);
        assert!(r.drift_pct.abs() < 3.0, "drift {}", r.drift_pct);
    }

    #[test]
    fn missing_tap() {
        let mut t = taps(&PATTERN, 500.0, 500.0);
        t.remove(5);
        let r = evaluate(&PATTERN, &t).unwrap();
        assert_eq!(r.missed, 1);
        assert!(r.notes[5].tap.is_none());
        assert!(r.extra.is_empty());
        assert!(r.mean_abs_err_pct < 1e-6);
    }

    #[test]
    fn missing_first_tap() {
        let mut t = taps(&PATTERN, 500.0, 500.0);
        t.remove(0);
        let r = evaluate(&PATTERN, &t).unwrap();
        assert_eq!(r.missed, 1);
        assert!(r.notes[0].tap.is_none());
        assert!((r.start_ms - 500.0).abs() < 1e-6);
    }

    #[test]
    fn extra_tap() {
        let mut t = taps(&PATTERN, 500.0, 500.0);
        t.insert(6, 500.0 + 500.0 * 3.5);
        let r = evaluate(&PATTERN, &t).unwrap();
        assert_eq!(r.missed, 0);
        assert_eq!(r.extra.len(), 1);
        assert!((r.extra[0].pos_q - 3.5).abs() < 1e-6);
    }

    #[test]
    fn tempo_drift_is_reported() {
        // 1拍ごとに 2% ずつ遅くなる
        let p: Vec<f64> = (0..16).map(|i| i as f64 * 0.5).collect();
        let t: Vec<f64> = p.iter().map(|&x| 500.0 * x * (1.0 + 0.01 * x)).collect();
        let r = evaluate(&p, &t).unwrap();
        assert!(r.drift_pct > 10.0, "drift {}", r.drift_pct);
        let t2: Vec<f64> = p.iter().map(|&x| 500.0 * x * (1.0 - 0.01 * x)).collect();
        let r2 = evaluate(&p, &t2).unwrap();
        assert!(r2.drift_pct < -10.0, "drift {}", r2.drift_pct);
    }

    #[test]
    fn too_few_taps() {
        assert!(evaluate(&PATTERN, &[100.0]).is_none());
    }
}
