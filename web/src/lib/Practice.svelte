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
    <button class="back" onclick={onmenu}>← 目次</button>
    <div class="title">
      <span class="no num">{String(level.id).padStart(2, '0')}</span>
      <span class="name">{level.name}</span>
    </div>
    <dl class="meta">
      <div><dt>目標</dt><dd>{targetLabel(level.target_bpm, ex.compound)}</dd></div>
      <div><dt>許容</dt><dd class="num">±{level.max_err_pct}%</dd></div>
      <div>
        <dt>直近</dt>
        <dd class="tally num" title="直近5回（●合格 ×不合格）">
          {#each Array(5) as _, i}
            {@const r = level.stats.recent[i]}
            <i class:pass={r === true} class:fail={r === false}>{r === true ? '●' : r === false ? '×' : '·'}</i>
          {/each}
        </dd>
      </div>
    </dl>
  </header>

  <div
    role="group"
    aria-label="左に払うとやり直し、結果画面では右に払うと次の問題"
    class="stage"
    class:result={phase === 'result'}
    class:armed={true}
    class:flying={swipe.flying}
    style:transform={swipe.dx !== 0 ? `translateX(${swipe.dx}px) rotate(${swipe.dx / 30}deg)` : undefined}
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
        <p class="status">
          {#if taps.length === 0}
            譜面を読み、準備ができたら<em>自分のテンポ</em>で叩き始める
          {:else}
            <span class="num">{taps.length} / {onsetCount}</span>
          {/if}
        </p>
        <p class="swipe-hint">左に払うとやり直し</p>
        {#key flash}
          <button class="pad" class:hit={flash > 0} onpointerdown={padDown} aria-label="タップ">
            <span>TAP</span>
          </button>
        {/key}
        <p class="keys">
          <kbd>Space</kbd> <kbd>F</kbd> <kbd>J</kbd> 叩く　<kbd>Enter</kbd> 終了　<kbd>Backspace</kbd> やり直し　<kbd>Esc</kbd> 目次
        </p>
      </section>
    {:else if summary}
      <section class="sheet">
        <p class="swipe-hint">右に払うと次の問題 ／ 左に払うともう一度</p>
        <div class="verdict">
          {#if summary.evaluated}
            <span class="seal" class:retry={!summary.passed}>{summary.passed ? '合格' : '再挑戦'}</span>
          {/if}
          <div class="notes">
            {#if summary.promoted}
              <p class="promoted">第{summary.promoted}課へ進めます</p>
            {/if}
            {#each summary.reasons as r}
              <p class="reason">{r}</p>
            {/each}
            {#if summary.evaluated && summary.passed && !summary.promoted}
              <p class="ok">抜け・余分なし、ズレも許容内</p>
            {/if}
          </div>
        </div>

        {#if summary.evaluated}
          <table class="stats">
            <tbody>
              <tr>
                <th>テンポ</th>
                <td class="num">{tempoLabel(summary.bpm, ex.compound)}</td>
                <td class="sub">
                  {#if summary.tempo_met}
                    <span class="good">目標達成</span>　次は {targetLabel(summary.next_target_bpm, ex.compound)}
                  {:else if summary.passed && summary.target_bpm == null}
                    これを基準に、次の目標 {targetLabel(summary.next_target_bpm, ex.compound)}
                  {:else if summary.target_bpm != null}
                    目標 {tempoLabel(summary.target_bpm, ex.compound)}（合否には無関係）
                  {/if}
                </td>
              </tr>
              <tr>
                <th>平均のズレ</th>
                <td class="num">{fmt(summary.mean_abs_err_pct, 1)}%</td>
                <td class="sub">
                  約{fmt((summary.mean_abs_err_pct / 100) * summary.ms_per_quarter)}ms・最大 {fmt(summary.max_abs_err_pct)}%
                </td>
              </tr>
              <tr>
                <th>抜け／余分</th>
                <td class="num" class:bad={summary.missed + summary.extra > 0}>{summary.missed} / {summary.extra}</td>
                <td class="sub"></td>
              </tr>
              <tr>
                <th>テンポの揺れ</th>
                <td>{drift}</td>
                <td class="sub"></td>
              </tr>
              <tr>
                <th>読み始め</th>
                <td class="num">{fmt(Math.max(0, summary.start_ms) / 1000, 1)}秒</td>
                <td class="sub">表示から1小節目の頭まで</td>
              </tr>
              <tr>
                <th>次の課まで</th>
                <td colspan="2" class="promo">
                  <span class:done={summary.promotion.passes >= summary.promotion.needed}>
                    合格 <span class="num">{summary.promotion.passes}/{summary.promotion.needed}</span>
                  </span>
                  <span class:done={summary.promotion.tempo_met}>
                    目標テンポ {summary.promotion.tempo_met ? '達成' : '未達'}
                  </span>
                  <span class="sub">直近{summary.promotion.window}回</span>
                </td>
              </tr>
            </tbody>
          </table>
          <p class="legend">
            <span class="g">●</span> ±5%以内　<span class="w">◀12</span> 12%早い　<span class="w">12▶</span> 12%遅い（四分音符1拍に対して）　<span
              class="b">×</span
            > 抜け　<span class="b">+</span> 余分
          </p>
        {/if}

        <div class="actions">
          <button class="btn primary" onclick={next}>次の問題 <kbd>Enter</kbd></button>
          <button class="btn" onclick={retry}>同じ譜面をもう一度 <kbd>R</kbd></button>
        </div>
      </section>
    {/if}

    {#if phase === 'result'}
      <span class="stamp next" style:opacity={Math.max(0, swipe.dx / SWIPE_THRESHOLD)}>次へ</span>
    {/if}
    <span class="stamp retry" style:opacity={Math.max(0, -swipe.dx / SWIPE_THRESHOLD)}>もう一度</span>
  </div>
</div>

<style>
  .practice {
    min-height: 100dvh;
    display: grid;
    grid-template-rows: auto 1fr;
    max-width: 1100px;
    margin: 0 auto;
    padding: 12px 20px 20px;
    gap: 14px;
  }

  header {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px 20px;
    padding-bottom: 10px;
    border-bottom: 2px solid var(--rule-strong);
  }

  .back {
    min-height: 44px;
    padding: 0 16px;
    border: 1px solid var(--rule-strong);
    border-radius: 2px;
    background: transparent;
    font-weight: 700;
    letter-spacing: 0.08em;
    cursor: pointer;
    touch-action: manipulation;
  }

  .back:hover {
    background: color-mix(in srgb, var(--ink) 7%, transparent);
  }

  .title {
    display: flex;
    align-items: baseline;
    gap: 10px;
  }

  .title .no {
    font-size: 1.4rem;
    color: var(--shu);
  }

  .title .name {
    font-family: var(--serif);
    font-weight: 700;
    font-size: 1.25rem;
  }

  .meta {
    margin: 0 0 0 auto;
    display: flex;
    gap: 18px;
    font-size: 0.85rem;
  }

  .meta div {
    display: flex;
    gap: 6px;
    align-items: baseline;
  }

  .meta dt {
    color: var(--muted);
  }

  .meta dd {
    margin: 0;
  }

  .tally {
    display: inline-flex;
    gap: 3px;
  }

  .tally i {
    font-style: normal;
    width: 1ch;
    text-align: center;
    color: var(--muted);
  }

  .tally i.pass {
    color: var(--ink);
  }

  .tally i.fail {
    color: var(--shu);
  }

  /* 演奏中: 楽譜と TAP、結果: 楽譜と成績をまとめた1枚の紙 */
  .stage {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-height: 0;
  }

  .stage.result {
    background: var(--paper);
    color: #1b1a17;
    border: 1px solid #1b1a17;
    padding: 4px 0 16px;
    --ink: #1b1a17;
    --ink-2: #4a463e;
    --muted: #7d776b;
    --rule: #d2c9b6;
    --rule-strong: #1b1a17;
    --page: #faf7f0;
    --shu: #c4391d;
    --good: #3f7a4a;
    --warn: #b07a1a;
    --bad: #c4391d;
  }

  .stage.armed {
    touch-action: pan-y;
    user-select: none;
    -webkit-user-select: none;
  }

  .stage.result.armed {
    cursor: grab;
  }

  .stage.flying {
    transition: transform 220ms ease-out;
  }

  .score {
    flex: 1;
    min-height: 240px;
    overflow: hidden;
  }

  .play {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }

  .status {
    margin: 0;
    min-height: 1.6em;
    color: var(--ink-2);
  }

  .status em {
    font-style: normal;
    font-weight: 700;
    border-bottom: 2px solid var(--shu);
  }

  .status .num {
    font-size: 1.1rem;
  }


  .pad {
    width: min(100%, 560px);
    height: 128px;
    border: 1px solid var(--rule-strong);
    border-radius: 2px;
    background: transparent;
    cursor: pointer;
    touch-action: manipulation;
    user-select: none;
    -webkit-user-select: none;
  }

  .pad span {
    font-family: var(--serif);
    font-weight: 700;
    letter-spacing: 0.6em;
    padding-left: 0.6em;
    color: var(--muted);
  }

  .pad.hit {
    animation: hit 140ms ease-out;
  }

  @keyframes hit {
    from {
      background: var(--ink);
    }
  }

  .keys {
    margin: 0;
    font-size: 0.8rem;
    color: var(--muted);
  }

  /* 結果 */
  .sheet {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 0 20px;
  }

  .verdict {
    display: flex;
    align-items: center;
    gap: 18px;
    padding-top: 8px;
    border-top: 1px solid var(--rule);
  }

  .verdict .seal {
    font-size: 1.5rem;
    flex: none;
  }

  .verdict .seal.retry {
    font-size: 1.2rem;
  }

  .notes p {
    margin: 0;
  }

  .reason {
    color: var(--shu);
  }

  .promoted {
    font-family: var(--serif);
    font-weight: 700;
  }

  .ok {
    color: var(--ink-2);
  }

  .stats {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.92rem;
  }

  .stats th,
  .stats td {
    padding: 6px 8px 6px 0;
    border-bottom: 1px solid var(--rule);
    text-align: left;
    vertical-align: baseline;
  }

  .stats th {
    width: 7.5em;
    font-weight: 400;
    color: var(--muted);
    white-space: nowrap;
  }

  .stats td.num {
    width: 7.5em;
    font-size: 1.05rem;
    font-weight: 500;
    white-space: nowrap;
  }

  .stats .sub {
    color: var(--muted);
    font-size: 0.82rem;
  }

  .stats .bad {
    color: var(--bad);
  }

  .good {
    color: var(--good);
    font-weight: 700;
  }

  .promo span {
    margin-right: 14px;
    color: var(--muted);
  }

  .promo span.done {
    color: var(--ink);
    font-weight: 700;
  }

  .promo span.done::before {
    content: '✓ ';
    color: var(--good);
  }

  .legend {
    margin: 0;
    font-size: 0.78rem;
    color: var(--muted);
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
    gap: 10px;
    flex-wrap: wrap;
  }

  .stamp {
    position: absolute;
    top: 10%;
    z-index: 1;
    font-family: var(--serif);
    font-weight: 700;
    font-size: 1.5rem;
    letter-spacing: 0.12em;
    padding: 0.05em 0.5em;
    border: 3px solid;
    background: #faf7f0;
    pointer-events: none;
  }

  .stamp.next {
    left: 6%;
    color: #1b1a17;
    transform: rotate(-8deg);
  }

  .stamp.retry {
    right: 6%;
    color: #c4391d;
    transform: rotate(8deg);
  }

  .swipe-hint {
    display: none;
    margin: 0;
    font-size: 0.78rem;
    color: var(--muted);
    letter-spacing: 0.06em;
  }

  @media (max-width: 640px) {
    .practice {
      padding: 10px 14px 14px;
    }

    .meta {
      margin-left: 0;
      width: 100%;
      gap: 14px;
    }

    .keys,
    .actions {
      display: none;
    }

    .swipe-hint {
      display: block;
      text-align: center;
    }

    .sheet {
      padding: 0 14px;
    }

    .stats .sub {
      display: block;
    }

    .stats tr {
      display: grid;
      grid-template-columns: 6.5em 1fr;
    }

    .stats tr td.sub {
      grid-column: 2;
      border-bottom: 1px solid var(--rule);
      padding-top: 0;
    }

    .stats tr:has(td.sub:empty) td.sub {
      display: none;
    }

    .stats th,
    .stats td {
      border-bottom: none;
    }

    .stats tr {
      border-bottom: 1px solid var(--rule);
    }

    .stats tr td.sub {
      border-bottom: none;
    }
  }

  /* 広い画面では1画面に収める */
  @media (min-width: 641px) and (min-height: 640px) {
    .practice {
      height: 100dvh;
    }
  }
</style>
