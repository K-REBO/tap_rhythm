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
    <h1>tap rhythm</h1>
    <p>楽譜のリズムを読んで、叩いて答える練習。音は出ません — あなた自身のテンポを基準に、リズムの正確さと読む速さを測ります。</p>
    <button class="btn primary big" onclick={() => onstart(currentLevel.id)}>
      Lv{currentLevel.id} {currentLevel.name} から続ける <kbd>Enter</kbd>
    </button>
  </header>

  <ol class="levels">
    {#each levels as l (l.id)}
      <li>
        <button class="card" class:current={l.id === current} disabled={!l.unlocked} onclick={() => onstart(l.id)}>
          <div class="top">
            <span class="lv">Lv{l.id}</span>
            <span class="name">{l.name}</span>
            {#if !l.unlocked}<span class="lock" aria-label="ロック中">🔒</span>{/if}
          </div>
          <p class="desc">{l.description}</p>
          <div class="chips">
            {#each l.meters as m}<span>{m}</span>{/each}
          </div>
          {#if l.stats.attempts > 0}
            <div class="stats">
              <span class="dots">
                {#each Array(5) as _, i}
                  {@const r = l.stats.recent[i]}
                  <i class:pass={r === true} class:fail={r === false}></i>
                {/each}
              </span>
              <span>合格 {l.stats.passes}/{l.stats.attempts}</span>
              <span>目標 {targetLabel(l.target_bpm, compound(l))}</span>
              {#if l.stats.best_bpm > 0}<span>最高 {tempoLabel(l.stats.best_bpm, compound(l))}</span>{/if}
            </div>
          {/if}
        </button>
      </li>
    {/each}
  </ol>

  <footer>
    <p>
      合否は正確さだけで決まります（ゆっくりでOK）。最初に合格したテンポの +5% が目標テンポになり、達成するたびに少しずつ上がります。<br />
      直近5回中4回合格し、そのうち1回でも目標テンポを達成すると次のレベルが解放されます。
    </p>
    <button class="link" onclick={onreset}>成績をリセット</button>
  </footer>
</main>

<style>
  main {
    max-width: 1100px;
    margin: 0 auto;
    padding: 32px 16px 48px;
  }

  header {
    margin-bottom: 28px;
  }

  h1 {
    margin: 0 0 4px;
    font-size: 2rem;
    letter-spacing: -0.02em;
  }

  header p {
    margin: 0 0 16px;
    color: var(--muted);
    max-width: 60ch;
  }

  .big {
    padding: 0.8em 1.4em;
    font-size: 1.05rem;
  }

  .big kbd {
    margin-left: 0.4em;
  }

  .levels {
    list-style: none;
    padding: 0;
    margin: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
    gap: 12px;
  }

  .card {
    width: 100%;
    height: 100%;
    text-align: left;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 14px;
    padding: 14px 16px;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 6px;
    transition: border-color 0.15s, transform 0.15s;
  }

  .card:hover:not(:disabled) {
    border-color: var(--accent);
    transform: translateY(-1px);
  }

  .card.current {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }

  .card:disabled {
    cursor: not-allowed;
    opacity: 0.5;
  }

  .top {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }

  .lv {
    color: var(--accent);
    font-weight: 700;
  }

  .name {
    font-weight: 600;
  }

  .lock {
    margin-left: auto;
  }

  .desc {
    margin: 0;
    color: var(--muted);
    font-size: 0.88rem;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .chips span {
    font-size: 0.75rem;
    background: var(--surface-2);
    border-radius: 6px;
    padding: 0 6px;
  }

  .stats {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: center;
    font-size: 0.8rem;
    color: var(--muted);
  }

  .dots {
    display: inline-flex;
    gap: 3px;
  }

  .dots i {
    width: 8px;
    height: 8px;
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

  footer {
    margin-top: 28px;
    color: var(--muted);
    font-size: 0.85rem;
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 8px;
  }

  footer p {
    margin: 0;
  }

  .link {
    background: none;
    border: none;
    color: var(--muted);
    text-decoration: underline;
    cursor: pointer;
    padding: 0;
  }
</style>
