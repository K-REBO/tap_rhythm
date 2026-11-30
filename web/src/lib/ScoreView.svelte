<script lang="ts">
  import type { Exercise, SvgOut } from './rhythm';

  let {
    ex,
    version = 0,
    onrendered,
  }: { ex: Exercise; version?: number; onrendered?: () => void } = $props();

  let w = $state(0);
  let h = $state(0);
  const PAD = 20;

  // 譜線間隔は画面幅に応じて 9〜18px
  const out: SvgOut | null = $derived.by(() => {
    void version;
    if (w < 80 || h < 60) return null;
    const sp = Math.min(18, Math.max(9, w / 70));
    return ex.svg(w - PAD * 2, h - PAD * 2, sp) as SvgOut;
  });

  $effect(() => {
    if (out) requestAnimationFrame(() => onrendered?.());
  });
</script>

<div class="wrap" bind:clientWidth={w} bind:clientHeight={h}>
  {#if out}
    <div class="paper" style:width="{out.width + PAD * 2}px" style:height="{out.height + PAD * 2}px">
      {@html out.svg}
    </div>
  {/if}
</div>

<style>
  .wrap {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 0;
  }

  .paper {
    background: var(--paper);
    border-radius: 14px;
    box-shadow: var(--shadow);
    padding: 20px;
    max-width: 100%;
  }

  .paper :global(svg) {
    display: block;
    width: 100%;
    height: 100%;
  }
</style>
