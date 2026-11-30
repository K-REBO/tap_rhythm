<script lang="ts">
  import { tempoLabel, targetLabel, type LevelInfo } from './rhythm';

  let {
    levels,
    current,
    onstart,
    onreset,
  }: {
    levels: LevelInfo[];
    current: number;
    onstart: (id: number) => void;
    onreset: () => void;
  } = $props();

  const compound = (l: LevelInfo) => l.meters.every((m) => ['6/8', '9/8', '12/8'].includes(m));
  const currentLevel = $derived(levels.find((l) => l.id === current) ?? levels[0]);
  const pad = (n: number) => String(n).padStart(2, '0');

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault();
      onstart(currentLevel.id);
    }
  }
</script>

<svelte:window {onkeydown} />

<main>
  <header>
    <p class="kicker">リズム読譜の練習帳</p>
    <h1>tap rhythm</h1>
    <p class="lead">
      楽譜を読んで、叩いて答える。音は鳴りません。<br />
      あなた自身のテンポを基準に、リズムの正確さと読む速さを測ります。
    </p>
    <button class="btn primary resume" onclick={() => onstart(currentLevel.id)}>
      <span class="num">{pad(currentLevel.id)}</span>
      {currentLevel.name} から続ける
      <kbd>Enter</kbd>
    </button>
  </header>

  <h2>目次</h2>
  <ol class="toc">
    {#each levels as l (l.id)}
      <li class:locked={!l.unlocked} class:current={l.id === current}>
        <button disabled={!l.unlocked} onclick={() => onstart(l.id)}>
          <span class="no num">{pad(l.id)}</span>
          <span class="body">
            <span class="name">{l.name}</span>
            <span class="desc">{l.description}</span>
            <span class="meters num">{l.meters.join('  ')}</span>
          </span>
          <span class="side">
            {#if !l.unlocked}
              <span class="state">未開放</span>
            {:else if l.stats.attempts > 0}
              <span class="tally num" title="直近5回（●合格 ×不合格）">
                {#each Array(5) as _, i}
                  {@const r = l.stats.recent[i]}
                  <i class:pass={r === true} class:fail={r === false}>{r === true ? '●' : r === false ? '×' : '·'}</i>
                {/each}
              </span>
              <span class="state">目標 {targetLabel(l.target_bpm, compound(l))}</span>
              {#if l.stats.best_bpm > 0}
                <span class="state">最高 {tempoLabel(l.stats.best_bpm, compound(l))}</span>
              {/if}
            {:else}
              <span class="state">未着手</span>
            {/if}
          </span>
        </button>
      </li>
    {/each}
  </ol>

  <footer>
    <p>
      合否は正確さだけで決まります。ゆっくりで構いません。<br />
      最初に合格したテンポの +5% が目標テンポになり、達成するたびに少しずつ上がります。<br />
      直近5回中4回合格し、そのうち1回でも目標テンポに届けば次の課へ進めます。
    </p>
    <button class="link" onclick={onreset}>成績を消去</button>
  </footer>
</main>

<style>
  main {
    max-width: 760px;
    margin: 0 auto;
    padding: 48px 20px 64px;
  }

  .kicker {
    margin: 0;
    font-size: 0.8rem;
    letter-spacing: 0.3em;
    color: var(--shu);
  }

  h1 {
    margin: 4px 0 12px;
    font-family: var(--serif);
    font-weight: 700;
    font-size: clamp(2.4rem, 8vw, 3.4rem);
    letter-spacing: 0.02em;
    line-height: 1.1;
  }

  .lead {
    margin: 0 0 24px;
    color: var(--ink-2);
  }

  .resume {
    display: inline-flex;
    align-items: baseline;
    gap: 0.6em;
    padding: 0.8em 1.3em;
    font-size: 1rem;
  }

  h2 {
    margin: 48px 0 0;
    padding-bottom: 6px;
    font-family: var(--serif);
    font-weight: 500;
    font-size: 1rem;
    letter-spacing: 0.4em;
    border-bottom: 2px solid var(--rule-strong);
  }

  .toc {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .toc li {
    border-bottom: 1px solid var(--rule);
  }

  .toc button {
    width: 100%;
    display: grid;
    grid-template-columns: 3.2em 1fr auto;
    gap: 12px;
    align-items: start;
    padding: 14px 4px;
    background: none;
    border: none;
    text-align: left;
    cursor: pointer;
  }

  .toc button:hover:not(:disabled) .name {
    text-decoration: underline;
    text-decoration-thickness: 1px;
    text-underline-offset: 4px;
  }

  .toc button:disabled {
    cursor: default;
  }

  .no {
    font-size: 1.6rem;
    line-height: 1.1;
    color: var(--muted);
  }

  .current .no {
    color: var(--shu);
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .name {
    font-family: var(--serif);
    font-weight: 700;
    font-size: 1.15rem;
  }

  .desc {
    color: var(--ink-2);
    font-size: 0.88rem;
  }

  .meters {
    font-size: 0.78rem;
    color: var(--muted);
    white-space: pre;
  }

  .side {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 2px;
    font-size: 0.8rem;
    color: var(--muted);
    white-space: nowrap;
  }

  .tally {
    display: inline-flex;
    gap: 3px;
    font-size: 0.85rem;
  }

  .tally i {
    font-style: normal;
    width: 1ch;
    text-align: center;
  }

  .tally i.pass {
    color: var(--ink);
  }

  .tally i.fail {
    color: var(--shu);
  }

  .locked .no,
  .locked .name,
  .locked .desc,
  .locked .meters {
    color: var(--muted);
    opacity: 0.6;
  }

  footer {
    margin-top: 32px;
    font-size: 0.82rem;
    color: var(--muted);
  }

  footer p {
    margin: 0 0 12px;
  }

  .link {
    background: none;
    border: none;
    padding: 0;
    color: var(--muted);
    text-decoration: underline;
    text-underline-offset: 3px;
    cursor: pointer;
  }

  @media (max-width: 560px) {
    main {
      padding-top: 32px;
    }

    .toc button {
      grid-template-columns: 2.4em 1fr;
    }

    .no {
      font-size: 1.25rem;
    }

    .side {
      grid-column: 2;
      flex-direction: row;
      flex-wrap: wrap;
      align-items: center;
      gap: 4px 12px;
    }
  }
</style>
