<script lang="ts">
  // Effects on the phone: a plain list to start and stop them; nothing of an
  // instance or definition is edited here (ADR-0122, board Phone).
  import MuteButton from "../components/MuteButton.svelte";
  import { effectMute } from "../lib/mute";
  import { FLASH_WARNING, phoneRows } from "../lib/effects";
  import type { ScreenContext } from "../screens/context";

  let { ctx }: { ctx: ScreenContext } = $props();

  const rows = $derived(phoneRows(ctx.show));
</script>

<!-- @req FR-808, FR-992 -->
<div class="list" aria-label="Effects">
  <button type="button" class="all" onclick={() => ctx.send({ type: "StopAllEffects" })}>
    Stop all
  </button>
  <!-- @req NFR-072 -->
  {#each ctx.show.refused_effects ?? [] as message, i (i)}
    <p class="warn" role="alert">⚠ {message}</p>
  {/each}
  {#each rows as row (row.name)}
    <div class={["row", { running: row.on, muted: row.muted }]}>
      <div class="text">
        <span class="name">{row.name}</span>
        <span class="type">
          {row.definition}
          {#if row.waiting}· {row.waiting}{/if}
          {#if row.warn}<span class="warn">⚠ {row.warn} unset</span>{/if}
        </span>
        <!-- @req FR-838 -->
        {#if row.flashing}
          <span class="warn" role="alert">⚠ {FLASH_WARNING}</span>
        {/if}
      </div>
      <!-- @req FR-1283, FR-1284 -->
      <MuteButton
        name={row.name}
        muted={row.muted ?? false}
        onclick={() => ctx.send(effectMute(row.name, !row.muted))}
      />
      <button
        type="button"
        class="toggle"
        aria-label={`${row.on ? "Stop" : "Start"} ${row.name}`}
        onclick={() =>
          ctx.send({ type: row.on ? "ReleaseEffect" : "LaunchEffect", name: row.name })}
      >
        {row.on ? "Stop" : "Start"}
      </button>
    </div>
  {:else}
    <p class="intro">No effect instance yet.</p>
  {/each}
</div>

<style>
  .list {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0 12px 12px;
    display: flex;
    flex-direction: column;
  }
  .all {
    flex-shrink: 0;
    align-self: flex-end;
    min-height: 48px;
    margin: 8px 0;
    padding: 0 16px;
  }
  .intro {
    margin: 0;
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .row {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 64px;
    padding: 6px 0;
    border-top: 1px solid var(--line);
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name,
  .type {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name {
    font-weight: 600;
  }
  .type {
    font-size: var(--fs-small);
    color: var(--muted);
  }
  p {
    margin: 0;
  }
  .warn {
    font-size: var(--fs-small);
    color: var(--warn-text);
  }
  /* @req FR-1284 */
  .row.muted .text {
    opacity: 0.5;
  }
  .toggle {
    min-width: 84px;
    min-height: 48px;
  }
  .running .toggle {
    border-color: var(--ok);
    color: var(--ok);
  }
</style>
