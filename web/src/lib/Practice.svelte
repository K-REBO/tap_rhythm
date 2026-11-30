<script lang="ts">
  import { onDestroy } from 'svelte';
  import ScoreView from './ScoreView.svelte';
  import {
    idleLimit,
    randomSeed,
    saveProgress,
    targetLabel,
    tempoLabel,
    type Exercise,
    type LevelInfo,
    type Summary,
    type Trainer,
  } from './rhythm';

  let {
    trainer,
    levelId,
    levels,
    onmenu,
    onprogress,
  }: {
    trainer: Trainer;
    levelId: number;
    levels: LevelInfo[];
    onmenu: () => void;
    onprogress: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let ex: Exercise = $state(trainer.new_exercise(levelId, randomSeed()));
  let phase: 'play' | 'result' = $state('play');
  let taps: number[] = $state([]);
  let shownAt: number | null = null;
  let lastTapAt = 0;
  let summary: Summary | null = $state(null);
  let version = $state(0);
  let flash = $state(0);

  const onsetCount = $derived(ex.onsets().length);
  const level = $derived(levels.find((l) => l.id === ex.level_id)!);

  function replace(next: Exercise) {
    const old = ex;
    ex = next;
    old.free();
    phase = 'play';
    taps = [];
    shownAt = null;
    lastTapAt = 0;
    summary = null;
    version++;
  }

  function next() {
    replace(trainer.new_exercise(summary?.promoted ?? ex.level_id, randomSeed()));
  }

  function retry() {
    replace(trainer.new_exercise(ex.level_id, ex.seed));
  }

  /** 譜面が画面に出た時刻を、読み始めの基準にする */
  function rendered() {
    if (phase === 'play' && shownAt === null) shownAt = performance.now();
  }

  /** ts はイベント発生時刻（performance.now() と同じ時間軸） */
  function tap(ts: number) {
    if (phase !== 'play' || shownAt === null || ts < shownAt) return;
    taps.push(ts - shownAt);
    lastTapAt = ts;
    flash++;
  }

  function finish() {
    if (phase !== 'play') return;
    summary = trainer.submit(ex, $state.snapshot(taps)) as Summary;
    saveProgress(trainer);
    phase = 'result';
    version++;
    onprogress();
  }

  // 一定時間叩かなければ自動で終了
  const timer = setInterval(() => {
    if (phase !== 'play' || taps.length < 2) return;
    const limit = idleLimit(taps, taps.length >= onsetCount);
    if (performance.now() - lastTapAt > limit) finish();
  }, 50);
  onDestroy(() => {
    clearInterval(timer);
    ex.free();
  });

  // 結果画面: 楽譜カードを右に払うと次の問題、左に払うともう一度
  const SWIPE_THRESHOLD = 90;
  let swipe = $state({ dx: 0, flying: false });
  let swipeStart: { x: number; y: number; id: number; t: number } | null = null;

  function swipeDown(e: PointerEvent) {
    if (swipe.flying || !e.isPrimary) return;
    // ボタンは普通に押せるようにする
    if ((e.target as HTMLElement).closest('button')) return;
    swipeStart = { x: e.clientX, y: e.clientY, id: e.pointerId, t: e.timeStamp };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function swipeMove(e: PointerEvent) {
    if (!swipeStart || e.pointerId !== swipeStart.id) return;
    const dx = e.clientX - swipeStart.x;
    // 演奏中は左（やり直し）だけ。右は少し動くだけにする
    swipe.dx = phase === 'play' && dx > 0 ? dx * 0.15 : dx;
  }

  function swipeUp(e: PointerEvent) {
    if (!swipeStart || e.pointerId !== swipeStart.id) return;
    const dx = e.clientX - swipeStart.x;
    const v = dx / Math.max(1, e.timeStamp - swipeStart.t); // px/ms
    swipeStart = null;
    const allowed = phase === 'result' || dx < 0;
    if (allowed && (Math.abs(dx) > SWIPE_THRESHOLD || (Math.abs(dx) > 30 && Math.abs(v) > 0.6))) {
      const dir = Math.sign(dx);
      swipe.flying = true;
      swipe.dx = dir * window.innerWidth * 1.2;
      setTimeout(() => {
        swipe = { dx: 0, flying: false };
        if (dir > 0) next();
        else retry();
      }, 220);
    } else {
      swipe.flying = true;
      swipe.dx = 0;
      setTimeout(() => (swipe.flying = false), 220);
    }
  }

  function swipeCancel() {
    swipeStart = null;
    swipe = { dx: 0, flying: false };
  }

  const TAP_KEYS = new Set([' ', 'f', 'j', 'd', 'k']);

  function onkeydown(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const k = e.key.toLowerCase();
    if (phase === 'play') {
      if (TAP_KEYS.has(k)) {
        e.preventDefault();
        if (!e.repeat) tap(e.timeStamp);
      } else if (k === 'enter') {
        e.preventDefault();
        finish();
      } else if (k === 'backspace') {
        e.preventDefault();
        retry();
      } else if (k === 'escape') {
        onmenu();
      }
    } else {
      if (k === 'enter' || k === 'n') {
        e.preventDefault();
        next();
      } else if (k === 'r') {
        retry();
      } else if (k === 'escape') {
        onmenu();
      }
    }
  }

  function padDown(e: PointerEvent) {
    e.preventDefault();
    tap(e.timeStamp);
  }

  function fmt(n: number, d = 0) {
    return n.toFixed(d);
  }

  const drift = $derived.by(() => {
    if (!summary) return '';
    const d = summary.drift_pct;
    if (Math.abs(d) < 5) return '安定';
    return d > 0 ? `後半で ${fmt(d)}% 遅くなった（もたり）` : `後半で ${fmt(-d)}% 速くなった（走り）`;
  });
</script>

<svelte:window {onkeydown} />

<div class="practice">
  <header>
    <button class="back" onclick={onmenu}>← メニュー</button>
    <div class="title">
      <span class="lv">Lv{level.id}</span>
      <span class="name">{level.name}</span>
    </div>
    <div class="meta">
      <span>目標 <b>{targetLabel(level.target_bpm, ex.compound)}</b></span>
      <span>許容ズレ <b>{level.max_err_pct}%</b></span>
      <span class="dots" title="直近5回">
        {#each Array(5) as _, i}
          {@const r = level.stats.recent[i]}
          <i class:pass={r === true} class:fail={r === false}></i>
        {/each}
      </span>
    </div>
  </header>

  <div
    role="group"
    aria-label="左に払うとやり直し、結果画面では右に払うと次の問題"
    class="stage"
    class:card={phase === 'result'}
    class:armed={true}
    class:flying={swipe.flying}
    style:transform={swipe.dx !== 0
      ? `translateX(${swipe.dx}px) rotate(${swipe.dx / 30}deg)`
      : undefined}
    onpointerdown={swipeDown}
    onpointermove={swipeMove}
    onpointerup={swipeUp}
    onpointercancel={swipeCancel}
  >
    <section class="score">
      {#key ex}
        <ScoreView {ex} {version} onrendered={rendered} />
      {/key}
    </section>


    {#if phase === 'play'}
      <section class="play">
        <p class="hint" class:started={taps.length > 0}>
          {#if taps.length === 0}
            譜面を読んで、準備ができたら<b>自分のテンポ</b>で叩き始めてください
          {:else}
            打鍵 <b>{taps.length}</b> / {onsetCount}
          {/if}
        </p>
        <p class="swipe-hint">カードを <b>← 左に払うとやり直し</b></p>
        {#key flash}
          <button class="pad" class:hit={flash > 0} onpointerdown={padDown} aria-label="タップ">
            TAP
          </button>
        {/key}
        <p class="keys">
          <kbd>Space</kbd> <kbd>F</kbd> <kbd>J</kbd> 叩く ・ <kbd>Enter</kbd> 終了 ・ <kbd>Backspace</kbd> やり直し ・
          <kbd>Esc</kbd> メニュー
        </p>
      </section>
    {:else if summary}
      <section class="result">
        <p class="swipe-hint">カードを <b>→ 右に払うと次の問題</b>、<b>← 左に払うともう一度</b></p>
        <div class="verdict">
          {#if summary.evaluated}
            <span class="badge" class:ok={summary.passed}>{summary.passed ? '合格' : '不合格'}</span>
          {/if}
          {#if summary.reasons.length}
            <span class="reasons">{summary.reasons.join(' / ')}</span>
          {/if}
          {#if summary.promoted}
            <span class="promoted">Lv{summary.promoted} に昇格！</span>
          {/if}
        </div>

        {#if summary.evaluated}
          <dl class="stats">
            <div>
              <dt>テンポ</dt>
              <dd>
                {tempoLabel(summary.bpm, ex.compound)}
                {#if summary.tempo_met}
                  <small class="good">目標達成！ 次の目標 {targetLabel(summary.next_target_bpm, ex.compound)}</small>
                {:else if summary.passed && summary.target_bpm == null}
                  <small>このテンポを基準に、次の目標 {targetLabel(summary.next_target_bpm, ex.compound)}</small>
                {:else if summary.target_bpm != null}
                  <small>目標 {tempoLabel(summary.target_bpm, ex.compound)}（合否には影響しません）</small>
                {/if}
              </dd>
            </div>
            <div>
              <dt>平均ズレ</dt>
              <dd>
                {fmt(summary.mean_abs_err_pct, 1)}%
                <small>≈{fmt((summary.mean_abs_err_pct / 100) * summary.ms_per_quarter)}ms ・ 最大 {fmt(summary.max_abs_err_pct)}%</small>
              </dd>
            </div>
            <div>
              <dt>抜け / 余分</dt>
              <dd class:bad={summary.missed + summary.extra > 0}>{summary.missed} / {summary.extra}</dd>
            </div>
            <div>
              <dt>テンポ変化</dt>
              <dd>{drift}</dd>
            </div>
            <div>
              <dt>昇格まで</dt>
              <dd class="promo">
                <span class:ok={summary.promotion.passes >= summary.promotion.needed}>
                  正確に合格 {summary.promotion.passes}/{summary.promotion.needed}
                </span>
                <span class:ok={summary.promotion.tempo_met}>
                  目標テンポ {summary.promotion.tempo_met ? '達成' : 'まだ'}
                </span>
                <small>直近{summary.promotion.window}回で判定</small>
              </dd>
            </div>
            <div>
              <dt>読み始め</dt>
              <dd>{fmt(summary.start_ms / 1000, 1)}秒 <small>表示から1小節目の頭まで</small></dd>
            </div>
          </dl>
          <p class="legend">
            <span class="g">●</span> ±5%以内 ・ <span class="w">◀12</span> 12%早い ・ <span class="w">12▶</span> 12%遅い
            （♩1拍に対する%）・ <span class="b">✕</span> 抜け ・ <span class="b">+</span> 余分なタップ
          </p>
        {/if}

        <div class="actions">
          <button class="btn primary" onclick={next}>次の問題 <kbd>Enter</kbd></button>
          <button class="btn" onclick={retry}>同じ譜面をもう一度 <kbd>R</kbd></button>
        </div>
      </section>
    {/if}
    {#if phase === 'result'}
      <span class="stamp next" style:opacity={Math.max(0, swipe.dx / SWIPE_THRESHOLD)}>次の問題 →</span>
    {/if}
    <span class="stamp retry" style:opacity={Math.max(0, -swipe.dx / SWIPE_THRESHOLD)}>← もう一度</span>
  </div>
</div>

<style>
  .practice {
    min-height: 100dvh;
    display: grid;
    grid-template-rows: auto 1fr;
    max-width: 1200px;
    margin: 0 auto;
    padding: 12px 16px 16px;
    gap: 12px;
  }

  header {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  .back {
    border: 1px solid var(--line);
    background: var(--surface);
    border-radius: 999px;
    min-height: 44px;
    padding: 0 18px;
    font-weight: 600;
    cursor: pointer;
    touch-action: manipulation;
  }

  .back:hover {
    border-color: var(--muted);
  }

  .title {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }

  .lv {
    font-weight: 700;
    color: var(--accent);
  }

  .name {
    font-weight: 600;
    font-size: 1.1rem;
  }

  .meta {
    margin-left: auto;
    display: flex;
    gap: 16px;
    align-items: center;
    color: var(--muted);
    font-size: 0.9rem;
  }

  .meta b {
    color: var(--text);
  }

  .dots {
    display: inline-flex;
    gap: 4px;
  }

  .dots i {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    border: 1.5px solid var(--line);
  }

  .dots i.pass {
    background: var(--good);
    border-color: var(--good);
  }

  .dots i.fail {
    border-color: var(--bad);
  }

  /* 演奏中は楽譜とTAPボタン、結果画面では楽譜と成績をまとめた1枚のカード */
  .stage {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
  }

  .stage.card {
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 20px;
    padding: 12px;
    box-shadow: var(--shadow);
  }

  .score {
    flex: 1;
    min-height: 240px;
    overflow: hidden;
  }

  .stage.armed {
    cursor: grab;
    touch-action: pan-y;
    user-select: none;
    -webkit-user-select: none;
  }

  .stage.flying {
    transition: transform 220ms ease-out;
  }

  .stamp {
    position: absolute;
    top: 12%;
    z-index: 1;
    padding: 0.2em 0.7em;
    border: 3px solid;
    border-radius: 10px;
    font-weight: 800;
    font-size: 1.3rem;
    background: var(--paper);
    pointer-events: none;
  }

  .stamp.next {
    left: 8%;
    color: var(--good);
    transform: rotate(-12deg);
  }

  .stamp.retry {
    right: 8%;
    color: var(--warn);
    transform: rotate(12deg);
  }

  .swipe-hint {
    display: none;
    margin: 0;
    font-size: 0.85rem;
    color: var(--muted);
  }

  .play,
  .result {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
  }

  .hint {
    margin: 0;
    color: var(--warn);
    min-height: 1.5em;
  }

  .hint.started {
    color: var(--muted);
  }

  .pad {
    width: min(100%, 520px);
    height: 120px;
    border-radius: 18px;
    border: 2px solid var(--line);
    background: var(--surface);
    font-weight: 700;
    letter-spacing: 0.3em;
    color: var(--muted);
    cursor: pointer;
    touch-action: manipulation;
    user-select: none;
    -webkit-user-select: none;
  }

  .pad.hit {
    animation: hit 160ms ease-out;
  }

  @keyframes hit {
    from {
      background: var(--accent);
      color: var(--accent-ink);
      border-color: var(--accent);
    }
  }

  .keys {
    margin: 0;
    color: var(--muted);
    font-size: 0.85rem;
    text-align: center;
  }

  .verdict {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 10px;
  }

  .badge {
    padding: 0.2em 0.9em;
    border-radius: 999px;
    font-weight: 700;
    background: var(--bad);
    color: #fff;
  }

  .badge.ok {
    background: var(--good);
  }

  .reasons {
    color: var(--bad);
  }

  .promoted {
    color: var(--warn);
    font-weight: 700;
  }

  .stats {
    margin: 0;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: 8px;
    width: 100%;
  }

  .stats div {
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 8px 12px;
  }

  dt {
    color: var(--muted);
    font-size: 0.8rem;
  }

  dd {
    margin: 0;
    font-weight: 600;
    font-size: 1.05rem;
  }

  dd small {
    display: block;
    font-weight: 400;
    font-size: 0.78rem;
    color: var(--muted);
  }

  dd.bad {
    color: var(--bad);
  }

  dd small.good {
    color: var(--good);
    font-weight: 600;
  }

  .promo span {
    display: block;
    font-size: 0.92rem;
    color: var(--muted);
  }

  .promo span.ok {
    color: var(--good);
  }

  .promo span.ok::after {
    content: ' ✓';
  }

  .legend {
    margin: 0;
    font-size: 0.8rem;
    color: var(--muted);
    text-align: center;
  }

  .legend .g {
    color: var(--good);
  }

  .legend .w {
    color: var(--warn);
  }

  .legend .b {
    color: var(--bad);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    justify-content: center;
  }

  @media (max-width: 640px) {
    .meta {
      margin-left: 0;
      width: 100%;
      gap: 12px;
    }

    .keys {
      display: none;
    }

    .stats {
      grid-template-columns: 1fr 1fr;
    }

    .swipe-hint {
      display: block;
    }

    .actions {
      display: none;
    }

    .stats div {
      padding: 6px 10px;
    }

    dd {
      font-size: 0.95rem;
    }
  }

  /* 広い画面では1画面に収める */
  @media (min-width: 641px) and (min-height: 600px) {
    .practice {
      height: 100dvh;
    }
  }
</style>
