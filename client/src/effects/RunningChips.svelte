<script lang="ts">
  // The running instances as chips with a stop button each; those that do not
  // fit in the view bar open from "+N".
  import { flushSync } from "svelte";

  let {
    running,
    stop,
  }: {
    running: { name: string; group: string }[];
    stop: (name: string) => void;
  } = $props();

  let box: HTMLElement | undefined = $state();
  /** How many chips stand in the row; the others are behind "+N". */
  let fitting = $state(Number.POSITIVE_INFINITY);
  let more = $state(false);
  let width = $state(0);

  const shown = $derived(running.slice(0, fitting));
  const rest = $derived(running.slice(shown.length));
  const names = $derived(running.map((r) => `${r.name} ${r.group}`).join("\n"));

  $effect(() => {
    if (!box || typeof ResizeObserver === "undefined") return;
    const size = new ResizeObserver(() => (width = box?.clientWidth ?? 0));
    size.observe(box);
    return () => size.disconnect();
  });

  // @req FR-1099
  $effect(() => {
    void names;
    void width;
    const row = box;
    if (!row) return;
    queueMicrotask(() => {
      let next = running.length;
      for (;;) {
        fitting = next;
        flushSync();
        if (next === 0 || row.scrollWidth <= row.clientWidth) break;
        next -= 1;
      }
      if (next === running.length) more = false;
    });
  });

  function outside(event: PointerEvent) {
    if (!(event.target as Element).closest(".morechips")) more = false;
  }
</script>

<svelte:window onpointerdown={outside} onkeydown={(e) => e.key === "Escape" && (more = false)} />

{#snippet chip(r: { name: string; group: string })}
  <span class="chip">
    <span class="dot" aria-hidden="true"></span>
    {r.name}
    <em title={r.group}>{r.group}</em>
    <button type="button" aria-label={`Stop ${r.name} (running list)`} onclick={() => stop(r.name)}>
      ■
    </button>
  </span>
{/snippet}

<!-- @req FR-991, FR-1099 -->
<div class="running" role="region" aria-label="Running effects">
  <b>Running</b>
  <div class="chips" bind:this={box}>
    {#each shown as r (r.name)}
      {@render chip(r)}
    {:else}
      {#if running.length === 0}<span class="none">none</span>{/if}
    {/each}
  </div>
  {#if rest.length > 0}
    <div class="morechips">
      <button type="button" class="vb-btn" aria-expanded={more} onclick={() => (more = !more)}>
        +{rest.length}
      </button>
      {#if more}
        <div class="rest">
          {#each rest as r (r.name)}
            {@render chip(r)}
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .running {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
  }
  .chips {
    flex: 1;
    min-width: 0;
    display: flex;
    gap: 6px;
    overflow: hidden;
  }
  .chip {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 3px 0 10px;
    border: 1px solid var(--ok-line);
    border-radius: 14px;
    background: var(--ok-bg);
    color: var(--text);
    white-space: nowrap;
  }
  .chip .dot {
    width: 6px;
    height: 6px;
    border-radius: 3px;
    background: var(--ok);
  }
  .chip em {
    max-width: 180px;
    overflow: hidden;
    text-overflow: ellipsis;
    font-style: normal;
    color: var(--muted);
  }
  .chip button {
    min-height: 0;
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 11px;
    background: transparent;
    font-size: 11px;
  }
  .none {
    color: var(--muted);
  }
  .morechips {
    position: relative;
  }
  .rest {
    position: absolute;
    top: calc(100% + 6px);
    right: 0;
    z-index: 30;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    max-height: 60vh;
    overflow-y: auto;
    padding: 8px;
    border: 1px solid var(--control-line);
    border-radius: var(--radius);
    background: var(--surface-2);
  }
</style>
