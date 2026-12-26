<script lang="ts">
  // The Session page on the phone (board Phone, FR-506, FR-507): the bar and
  // beat, one launch button for each scene row, and the clips of one column at
  // a time with previous and next buttons, a swipe and a stop button.
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { ColumnState } from "../protocol/ColumnState";
  import type { Scene } from "../protocol/Scene";
  import type { State } from "../protocol/State";
  import {
    QUANTISE_OPTIONS,
    barAndBeat,
    beatNow,
    cellOf,
    clipState,
    columnsOf,
    launchMessage,
    launchRowMessage,
    launchable,
    lengthLabel,
    progress,
    refreshMs,
    rowState,
    sessionOf,
    stepColumn,
    stopColumnMessage,
    swipeStep,
    tempoOf,
    waitText,
  } from "../lib/session";

  let { show, send }: { show: State; send: (message: ClientMessage) => void } = $props();

  const session = $derived(sessionOf(show));
  const bpm = $derived(tempoOf(show));
  const columns = $derived(columnsOf(show));
  const scenes = $derived(show.scenes);

  // @req NFR-051
  const reduced =
    typeof window !== "undefined" && typeof window.matchMedia === "function"
      ? window.matchMedia("(prefers-reduced-motion: reduce)").matches
      : false;

  let now = $state(Date.now());
  $effect(() => {
    const every = refreshMs(bpm, reduced);
    if (every === "frame") {
      let id = 0;
      const step = () => {
        now = Date.now();
        id = requestAnimationFrame(step);
      };
      id = requestAnimationFrame(step);
      return () => cancelAnimationFrame(id);
    }
    const id = setInterval(() => (now = Date.now()), every);
    return () => clearInterval(id);
  });

  // @req FR-455
  const position = $derived(barAndBeat(beatNow(session, bpm, now)));
  const launchText = $derived(
    QUANTISE_OPTIONS.find((o) => o.value === session.quantise)?.label.toLowerCase() ?? "",
  );

  let shown = $state(0);
  const index = $derived(stepColumn(shown, columns.length, 0));
  const column = $derived(columns[index] as ColumnState | undefined);

  // @req FR-507
  let swipeFrom: number | undefined;
  function swipeStart(event: PointerEvent) {
    swipeFrom = event.clientX;
  }
  function swipeEnd(event: PointerEvent) {
    if (swipeFrom === undefined) return;
    const step = swipeStep(event.clientX - swipeFrom);
    swipeFrom = undefined;
    if (step !== 0) shown = stepColumn(index, columns.length, step);
  }

  function launch(scene: Scene) {
    if (column && launchable(cellOf(show, scene, column))) {
      send(launchMessage(column.name, scene.name));
    }
  }

  /** The words under a scene row. */
  function rowText(scene: Scene): string {
    const state = rowState(show, scene);
    return state === "waiting" ? "starts on the next bar…" : state;
  }
</script>

<div class="session" aria-label="Session">
  <div class="beat">
    <!-- @req FR-455, NFR-051 -->
    <span class="mono bar" aria-label="Bar {position.bar}, beat {position.beat}">
      bar {position.bar}
    </span>
    {#each { length: 4 } as _, i (i)}
      <span class={["sq", { on: position.beat === i + 1, first: i === 0 }]}></span>
    {/each}
    <span class="grow"></span>
    <!-- @req FR-444 -->
    <span class="launch">launch: {launchText}</span>
  </div>

  {#if columns.length === 0 || scenes.length === 0}
    <p class="hint">
      Make groups in Setup and save scenes from Live: groups become the columns, scenes the rows.
    </p>
  {:else}
    <!-- @req FR-506 -->
    <div class="rows" role="group" aria-label="Scene rows">
      {#each scenes as scene (scene.name)}
        {const state = $derived(rowState(show, scene))}
        <button
          type="button"
          class={["row", { playing: state === "playing", waiting: state === "waiting" }]}
          onclick={() => send(launchRowMessage(scene.name))}
        >
          <span class="play" aria-hidden="true">▶</span>
          <span class="words">
            <span class="name">{scene.name}</span>
            <span class="sub">{rowText(scene)}</span>
          </span>
        </button>
      {/each}
    </div>
    {#if column}
      <!-- @req FR-507 -->
      <div
        class="column"
        role="group"
        aria-label="Column {column.name}"
        onpointerdown={swipeStart}
        onpointerup={swipeEnd}
      >
        <div class="nav">
          <button
            type="button"
            class="step"
            aria-label="Previous column"
            onclick={() => (shown = stepColumn(index, columns.length, -1))}
          >
            ◀
          </button>
          <div class="title">
            <strong>{column.name}</strong>
            <span>column {index + 1} of {columns.length} · swipe for the next</span>
          </div>
          <button
            type="button"
            class="step"
            aria-label="Next column"
            onclick={() => (shown = stepColumn(index, columns.length, 1))}
          >
            ▶
          </button>
        </div>
        {#each scenes as scene (scene.name)}
          {const cell = $derived(cellOf(show, scene, column))}
          {#if launchable(cell)}
            {const state = $derived(clipState(column, scene.name))}
            {const wait = $derived(waitText(column, scene.name))}
            <!-- @req FR-442, FR-445, FR-446, FR-452, FR-453, FR-523 -->
            <button
              type="button"
              class={["clip", state]}
              title={wait}
              onclick={() => launch(scene)}
            >
              <span class="scene">{scene.name}</span>
              <!-- @req FR-837 -->
              <span class="what">
                {wait ?? (cell.kind === "effect" ? `${cell.instance} · holds` : lengthLabel(cell))}
              </span>
              <span
                class="prog"
                style:width={`${Math.round(progress(session, bpm, column, scene.name, cell, now) * 100)}%`}
              ></span>
            </button>
          {/if}
        {/each}
        <button
          type="button"
          class="stop"
          disabled={column.playing === null && column.queued === null}
          onclick={() => send(stopColumnMessage(column.name))}
        >
          ■ Stop {column.name}
        </button>
      </div>
    {/if}
  {/if}
</div>

<style>
  .session {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 4px 12px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .beat {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .bar {
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .sq {
    width: 12px;
    height: 12px;
    border-radius: 3px;
    background: var(--line);
  }
  .sq.on {
    background: var(--accent-text);
  }
  .sq.on.first {
    background: var(--warn);
  }
  .grow {
    flex: 1;
  }
  .launch {
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .hint {
    margin: 0;
    color: var(--muted);
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .row {
    flex-shrink: 0;
    height: 60px;
    justify-content: flex-start;
    gap: 12px;
    padding: 0 14px;
    background: var(--surface-2);
    border: 2px solid var(--line-strong);
    border-radius: 12px;
    text-align: left;
  }
  .row.playing {
    border-color: var(--ok);
    background: var(--ok-bg);
  }
  .row.waiting {
    border-color: var(--warn-text);
  }
  .play {
    width: 28px;
    height: 28px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 14px;
    background: #5e6673;
    color: #0b1210;
    font-size: 12px;
  }
  .playing .play {
    background: var(--ok);
  }
  .waiting .play {
    background: var(--warn-text);
    animation: blink 0.5s steps(2, start) infinite;
  }
  @keyframes blink {
    to {
      visibility: hidden;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .waiting .play {
      animation: none;
    }
  }
  .words {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name {
    font-size: 16px;
    font-weight: 700;
  }
  .sub {
    font-size: 11px;
    font-weight: 400;
    color: var(--muted);
  }
  .column {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 12px;
    touch-action: pan-y;
  }
  .nav {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .step {
    width: 44px;
    padding: 0;
    border-radius: 10px;
    border: 1px solid var(--line-strong);
  }
  .title {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
  }
  .title strong {
    font-size: 15px;
  }
  .title span {
    font-size: 11px;
    color: var(--muted);
  }
  .clip {
    position: relative;
    height: 48px;
    overflow: hidden;
    justify-content: flex-start;
    gap: 10px;
    padding: 0 12px;
    background: var(--surface-2);
    border: 2px solid var(--line);
    border-radius: 10px;
    text-align: left;
  }
  .clip.playing {
    border-color: var(--ok);
    background: var(--ok-bg);
  }
  .clip.waiting {
    border-color: var(--warn-text);
  }
  .scene {
    width: 48px;
    flex-shrink: 0;
    font-size: 11px;
    font-weight: 400;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .what {
    font-size: 14px;
    font-weight: 600;
  }
  .prog {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 3px;
    background: var(--ok);
  }
  .stop {
    height: 44px;
    border-radius: 10px;
    font-weight: 700;
  }
</style>
