<script lang="ts">
  import Menu from './lib/Menu.svelte';
  import Practice from './lib/Practice.svelte';
  import { clearProgress, createTrainer, type LevelInfo, type Trainer } from './lib/rhythm';

  let trainer: Trainer | null = $state(null);
  let levels: LevelInfo[] = $state([]);
  let current = $state(1);
  let screen: 'menu' | 'practice' = $state('menu');
  let levelId = $state(1);
  let error = $state('');

  function refresh() {
    if (!trainer) return;
    levels = trainer.levels() as LevelInfo[];
    current = trainer.current_level;
  }

  async function boot() {
    try {
      const [t] = await Promise.all([createTrainer(), document.fonts.load('20px Bravura')]);
      trainer = t;
      refresh();
    } catch (e) {
      error = String(e);
    }
  }
  boot();

  function start(id: number) {
    levelId = id;
    screen = 'practice';
  }

  function menu() {
    refresh();
    screen = 'menu';
  }

  async function reset() {
    if (!confirm('成績をすべて消去しますか？')) return;
    clearProgress();
    trainer?.free();
    trainer = await createTrainer();
    refresh();
  }
</script>

{#if error}
  <p class="state">読み込みに失敗しました: {error}</p>
{:else if !trainer}
  <p class="state">読み込み中…</p>
{:else if screen === 'menu'}
  <Menu {levels} {current} onstart={start} onreset={reset} />
{:else}
  <Practice {trainer} {levelId} {levels} onmenu={menu} onprogress={refresh} />
{/if}

<style>
  .state {
    padding: 48px 16px;
    text-align: center;
    color: var(--muted);
  }
</style>
