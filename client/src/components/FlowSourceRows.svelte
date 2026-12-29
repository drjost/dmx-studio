<script lang="ts">
  // The sources of one output channel as rows in priority order, moved by
  // dragging or with the buttons; read-only without `onmove` (FR-1016,
  // FR-1043, FR-1031).
  import FlowMark from "./FlowMark.svelte";
  import MuteButton from "./MuteButton.svelte";
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { SourceRow } from "../lib/flowfixture";

  let {
    rows,
    needle = "",
    onmove,
    send,
  }: {
    rows: SourceRow[];
    needle?: string;
    /** Moves the movable row `from` to the place `to`. */
    onmove?: (from: number, to: number) => void;
    /** Sends a mute; without it the rows offer none. */
    send?: ((message: ClientMessage) => void) | undefined;
  } = $props();

  const movable = $derived(rows.filter((r) => r.key).map((r) => r.id));
  let dragged: number | null = $state(null);
  let over: number | null = $state(null);

  function start(event: DragEvent, place: number) {
    dragged = place;
    event.dataTransfer?.setData("text/plain", String(place));
    event.stopPropagation();
  }

  function hover(event: DragEvent, place: number) {
    if (dragged === null || place < 0) return;
    event.preventDefault();
    over = place;
  }

  // @req FR-1043
  function drop(event: DragEvent, place: number) {
    if (dragged === null || place < 0) return;
    event.preventDefault();
    onmove?.(dragged, place);
    end();
  }

  function end() {
    dragged = null;
    over = null;
  }
</script>

<!-- @req FR-1281 -->
{#snippet mute(row: SourceRow)}
  {#if row.mute && send}
    {const found = $derived(row.mute)}
    <MuteButton name={found.name} muted={found.muted} onclick={() => send(found.toggle)} />
  {/if}
{/snippet}

<!-- @req FR-1016 -->
<ul class={{ moves: onmove }}>
  {#each rows as r (r.id)}
    {const place = $derived(movable.indexOf(r.id))}
    {const move = $derived(onmove !== undefined && place >= 0)}
    <li
      class={[
        "source",
        { counts: r.counts, muted: r.mute?.muted, over: place >= 0 && over === place },
      ]}
      style:--kind={r.colour}
      draggable={move}
      ondragstart={(e) => move && start(e, place)}
      ondragover={(e) => hover(e, place)}
      ondrop={(e) => drop(e, place)}
      ondragend={end}
    >
      {#if move}
        <span class="grip">
          <span aria-hidden="true">⠿</span>
          <span class="steps">
            <button
              type="button"
              aria-label={`Raise the priority of ${r.name}`}
              disabled={place === 0}
              onclick={() => onmove?.(place, place - 1)}
            >
              ▲
            </button>
            <button
              type="button"
              aria-label={`Lower the priority of ${r.name}`}
              disabled={place === movable.length - 1}
              onclick={() => onmove?.(place, place + 1)}
            >
              ▼
            </button>
          </span>
        </span>
      {:else if r.pinned}
        <span class="grip lock" title="Always on top">
          <svg
            aria-hidden="true"
            width="14"
            height="14"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
          >
            <rect x="5" y="11" width="14" height="10" rx="2"></rect>
            <path d="M8 11V7a4 4 0 0 1 8 0v4"></path>
          </svg>
        </span>
      {:else}
        <span class="grip">
          {#if !onmove}{@render mute(r)}{/if}
        </span>
      {/if}
      <span class="sq"></span>
      <span class="who">
        <span class="name"><FlowMark text={r.name} {needle} /></span>
        <span class="kind">
          {r.kind}{#if r.via}
            · <FlowMark text={r.via} {needle} />{/if}
        </span>
      </span>
      <span class="num sent" title="sent">{r.sent}</span>
      <span class="num" title="after processing">{r.level}</span>
      <span class="state">{r.state}</span>
      {#if onmove}
        <span>{@render mute(r)}</span>
      {/if}
    </li>
  {:else}
    <li class="none">nothing sends</li>
  {/each}
</ul>

<style>
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
  }
  li {
    display: grid;
    grid-template-columns: 34px 9px minmax(0, 1fr) 40px 40px 84px;
    gap: 8px;
    align-items: center;
    padding: 5px 8px;
    border-radius: 8px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--muted);
  }
  .moves li {
    grid-template-columns: 34px 9px minmax(0, 1fr) 40px 40px 84px 24px;
  }
  li.counts {
    border-color: var(--kind);
    color: var(--text);
  }
  /* @req FR-1284 */
  li.muted > :is(.sq, .who, .num, .state) {
    opacity: 0.5;
  }
  li.over {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  li.none {
    display: block;
    font-size: 12px;
  }
  .grip {
    display: flex;
    align-items: center;
    gap: 3px;
    color: var(--faint);
    cursor: grab;
  }
  .lock {
    cursor: default;
  }
  .steps {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .steps button {
    min-height: 0;
    width: 18px;
    height: 15px;
    padding: 0;
    font-size: 8px;
    line-height: 1;
    border-radius: 3px;
    border: 1px solid var(--line-strong);
    background: var(--surface-2);
    color: var(--muted);
  }
  .steps button:disabled {
    opacity: var(--dim-disabled);
  }
  .sq {
    width: 9px;
    height: 9px;
    border-radius: 2px;
    background: var(--kind);
  }
  .who {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .name,
  .kind {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .name {
    font-weight: 600;
    color: var(--text);
  }
  .kind {
    font-size: 11px;
    color: var(--muted);
  }
  .num {
    font-family: var(--mono);
    font-size: 12px;
    text-align: right;
  }
  .sent {
    color: var(--muted);
  }
  .state {
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
