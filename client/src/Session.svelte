<script lang="ts">
  // The Session page (ADR-0061): columns = groups and free columns, rows =
  // scenes, one clip per column. The server times every launch on the show
  // tempo; this page shows the State and counts the beat on from it.
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { ColumnState } from "./protocol/ColumnState";
  import type { Quantise } from "./protocol/Quantise";
  import type { Scene } from "./protocol/Scene";
  import type { State } from "./protocol/State";
  import {
    BEATS_PER_BAR,
    QUANTISE_OPTIONS,
    barAndBeat,
    beatNow,
    cellOf,
    clipState,
    CLIP_ICON,
    clipColour,
    clipName,
    clipSub,
    columnState,
    columnsOf,
    launchMessage,
    launchRowMessage,
    launchable,
    kindLabel,
    progress,
    quantiseMessage,
    refreshMs,
    instanceCell,
    paletteCell,
    setClipMessage,
    rowState,
    rowSub,
    sessionOf,
    tempoOf,
    stepColumn,
    stopColumnMessage,
    stopText,
    swipeStep,
    tempoMessage,
    waitText,
  } from "./lib/session";
  import { groupColour } from "./lib/groupcolours";
  import { changeOf } from "./lib/palettes";

  let {
    show,
    send,
    phone,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    phone: boolean;
  } = $props();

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

  let shown = $state(0);
  const index = $derived(stepColumn(shown, columns.length, 0));
  const phoneColumn = $derived(columns[index] as ColumnState | undefined);

  function setQuantise(event: Event) {
    send(quantiseMessage((event.target as HTMLSelectElement).value as Quantise));
  }

  function setTempo(event: Event) {
    const message = tempoMessage(Number((event.target as HTMLInputElement).value));
    if (message) send(message);
  }

  function launch(column: ColumnState, scene: Scene) {
    if (launchable(cellOf(show, scene, column))) send(launchMessage(column.name, scene.name));
  }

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

  // ---- effect clip (FR-837) ------------------------------------------------
  let effectScene = $state("");
  let effectColumn = $state("");
  let effectInstance = $state("");
  const instances = $derived(show.effects?.instances ?? []);
  const effectSceneName = $derived(effectScene || scenes[0]?.name || "");
  const effectColumnName = $derived(effectColumn || columns[0]?.name || "");
  const effectName = $derived(effectInstance || instances[0]?.name || "");
  const effectBefore = $derived(
    scenes.find((s) => s.name === effectSceneName)?.clips?.[effectColumnName],
  );

  // @req FR-837
  function applyEffect() {
    if (effectSceneName && effectColumnName && effectName)
      send(setClipMessage(effectSceneName, effectColumnName, instanceCell(effectName)));
  }

  function removeEffect() {
    if (effectSceneName && effectColumnName)
      send(setClipMessage(effectSceneName, effectColumnName, null));
  }

  // ---- palette clip (FR-950) -----------------------------------------------
  let paletteScene = $state("");
  let paletteColumn = $state("");
  let paletteName = $state("");
  let paletteFade = $state(true);
  let paletteSeconds = $state(2);
  const paletteSceneName = $derived(paletteScene || scenes[0]?.name || "");
  const paletteColumnName = $derived(paletteColumn || columns[0]?.name || "");
  const palette = $derived(paletteName || show.palettes[0]?.name || "");
  const paletteBefore = $derived(
    scenes.find((s) => s.name === paletteSceneName)?.clips?.[paletteColumnName],
  );

  // @req FR-950
  function applyPalette() {
    if (paletteSceneName && paletteColumnName && palette) {
      const change = changeOf(paletteFade, paletteSeconds);
      send(setClipMessage(paletteSceneName, paletteColumnName, paletteCell(palette, change)));
    }
  }

  function removePalette() {
    if (paletteSceneName && paletteColumnName)
      send(setClipMessage(paletteSceneName, paletteColumnName, null));
  }

  function title(column: ColumnState, scene: Scene): string {
    const cell = cellOf(show, scene, column);
    const wait = waitText(column, scene.name);
    return [`${scene.name} in ${column.name}`, kindLabel(cell), wait].filter(Boolean).join(" · ");
  }
</script>

{#snippet clip(column: ColumnState, scene: Scene)}
  {const cell = $derived(cellOf(show, scene, column))}
  {const state = $derived(clipState(column, scene.name))}
  {#if launchable(cell)}
    <!-- @req FR-445, FR-446, FR-452, FR-453, FR-523 -->
    <button
      type="button"
      class={["clip", cell.kind, state, { still: reduced }]}
      title={title(column, scene)}
      aria-label={title(column, scene)}
      onclick={() => launch(column, scene)}
    >
      <span class="name">{phone ? scene.name : kindLabel(cell)}</span>
      {#if state === "waiting"}
        <span class="wait">{waitText(column, scene.name)}</span>
      {:else if phone}
        <span class="wait">{kindLabel(cell)}</span>
      {/if}
      <span class="bar" aria-hidden="true">
        <span class="fill" style:width={`${Math.round(progress(column, scene.name) * 100)}%`}
        ></span>
      </span>
    </button>
  {:else if cell.kind === "stop"}
    <!-- @req FR-520 -->
    <span class="cell stop" title="Stops {column.name} when the row is launched">■ Stop</span>
  {:else}
    <!-- @req FR-449 -->
    <span class="cell empty" title="Keeps {column.name} running when the row is launched">
      keeps running
    </span>
  {/if}
{/snippet}

<section class={["session", { phone }]} aria-label="Session">
  {#if phone}
    <div class="head">
      <!-- @req FR-455, NFR-051 -->
      <div class="beat" aria-label="Bar {position.bar}, beat {position.beat}">
        <span class="count">{position.bar}.{position.beat}</span>
        {#each { length: BEATS_PER_BAR } as _, i (i)}
          <span class={["dot", { on: position.beat === i + 1, first: i === 0 }]}></span>
        {/each}
      </div>
      <label class="field">
        <span>BPM</span>
        <input
          type="number"
          min="40"
          max="240"
          step="1"
          value={Math.round(bpm)}
          aria-label="Tempo in beats per minute"
          onchange={setTempo}
        />
      </label>
      <!-- @req FR-444 -->
      <label class="field">
        <span>Launch</span>
        <select value={session.quantise} aria-label="Launch quantisation" onchange={setQuantise}>
          {#each QUANTISE_OPTIONS as option (option.value)}
            <option value={option.value}>{option.label}</option>
          {/each}
        </select>
      </label>
    </div>
  {/if}

  {#if columns.length === 0 || scenes.length === 0}
    <p class="hint">
      Make groups in Setup and save scenes from Live: groups become the columns, scenes the rows.
    </p>
  {:else if phone}
    <!-- @req FR-506 -->
    <div class="rows" role="group" aria-label="Scene rows">
      {#each scenes as scene (scene.name)}
        <button type="button" class="row-launch" onclick={() => send(launchRowMessage(scene.name))}>
          <span class="name">▶ {scene.name}</span>
          <span class="meta">{rowState(show, scene)}</span>
        </button>
      {/each}
    </div>
    {#if phoneColumn}
      <!-- @req FR-507 -->
      <div
        class="one-column"
        role="group"
        aria-label="Column {phoneColumn.name}"
        onpointerdown={swipeStart}
        onpointerup={swipeEnd}
      >
        <div class="column-nav">
          <button
            type="button"
            aria-label="Previous column"
            disabled={index === 0}
            onclick={() => (shown = stepColumn(index, columns.length, -1))}
          >
            ‹
          </button>
          <span class="column-name">
            {phoneColumn.name}
            <small>{columnState(phoneColumn)}</small>
          </span>
          <button
            type="button"
            aria-label="Next column"
            disabled={index >= columns.length - 1}
            onclick={() => (shown = stepColumn(index, columns.length, 1))}
          >
            ›
          </button>
        </div>
        <div class="phone-clips">
          {#each scenes as scene (scene.name)}
            {@render clip(phoneColumn, scene)}
          {/each}
        </div>
        <button
          type="button"
          class="stop-column"
          disabled={phoneColumn.playing === null && phoneColumn.queued === null}
          onclick={() => send(stopColumnMessage(phoneColumn.name))}
        >
          ■ Stop {phoneColumn.name}
        </button>
      </div>
    {/if}
  {:else}
    <div class="scroll">
      <!-- @req FR-440, FR-441, FR-454 -->
      <div class="sgrid" style:--columns={columns.length}>
        <span></span>
        {#each columns as column (column.name)}
          <div class="colhead">
            <span
              class="mark"
              style:background={groupColour(show, column.group ? column.name : null)}
            ></span>
            <span class="plain">{column.name}</span>
            <small>{column.group ? "" : "free"}</small>
          </div>
        {/each}

        {#each scenes as scene (scene.name)}
          {const rowText = $derived(rowSub(show, scene))}
          <!-- @req FR-448 -->
          <button
            type="button"
            class={["rowhead", { playing: rowText === "playing", waiting: rowText === "waiting…" }]}
            title="Launch all clips of this scene"
            onclick={() => send(launchRowMessage(scene.name))}
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
              <path d="M7 4l13 8-13 8z"></path>
            </svg>
            <span class="text">
              <span class="name">{scene.name}</span>
              <small>{rowText}</small>
            </span>
          </button>
          {#each columns as column (column.name)}
            {const cell = $derived(cellOf(show, scene, column))}
            {const state = $derived(clipState(column, scene.name))}
            {#if launchable(cell)}
              <!-- @req FR-445, FR-446, FR-452, FR-453, FR-523 -->
              <button
                type="button"
                class={["clip", state, { still: reduced }]}
                style:--kind={clipColour(cell.kind)}
                title={title(column, scene)}
                aria-label={title(column, scene)}
                aria-pressed={state === "playing"}
                onclick={() => launch(column, scene)}
              >
                <span class="top">
                  <span class="state" aria-hidden="true">{state === "stopped" ? "▷" : "▶"}</span>
                  <span class="name">{clipName(cell, scene.name)}</span>
                </span>
                <span class="line">
                  <svg
                    width="14"
                    height="14"
                    viewBox="0 0 24 24"
                    fill="none"
                    stroke="var(--kind)"
                    stroke-width="2.2"
                    stroke-linecap="round"
                    aria-hidden="true"
                  >
                    <path d={CLIP_ICON[cell.kind]}></path>
                  </svg>
                  {state === "waiting"
                    ? (waitText(column, scene.name) ?? clipSub(cell))
                    : clipSub(cell)}
                </span>
                <span class="bar" aria-hidden="true">
                  <span
                    class="fill"
                    style:width={`${Math.round(progress(column, scene.name) * 100)}%`}
                  ></span>
                </span>
              </button>
            {:else if cell.kind === "stop"}
              <!-- @req FR-520 -->
              <span class="cell stop" title="Stops {column.name} when the row is launched">
                ■ Stop
              </span>
            {:else}
              <!-- @req FR-449 -->
              <span class="cell empty" title="Keeps {column.name} running when the row is launched">
                empty · keeps running
              </span>
            {/if}
          {/each}
        {/each}

        <span class="stoplabel">Stop column</span>
        {#each columns as column (column.name)}
          <!-- @req FR-450 -->
          <button
            type="button"
            class="stop-column"
            disabled={column.playing === null && column.queued === null}
            aria-label="Stop {column.name}"
            onclick={() => send(stopColumnMessage(column.name))}
          >
            <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
              <rect x="5" y="5" width="14" height="14" rx="2"></rect>
            </svg>
            {stopText(column)}
          </button>
        {/each}
      </div>
      <!-- @req FR-837, FR-818, FR-993 -->
      {#if instances.length > 0}
        <details class="script">
          <summary>Effect clip</summary>
          <div class="script-form">
            <label>
              <span>Scene</span>
              <select
                value={effectSceneName}
                onchange={(e) => (effectScene = e.currentTarget.value)}
              >
                {#each scenes as scene (scene.name)}
                  <option value={scene.name}>{scene.name}</option>
                {/each}
              </select>
            </label>
            <label>
              <span>Column</span>
              <select
                value={effectColumnName}
                onchange={(e) => (effectColumn = e.currentTarget.value)}
              >
                {#each columns as column (column.name)}
                  <option value={column.name}>{column.name}</option>
                {/each}
              </select>
            </label>
            <label>
              <span>Instance</span>
              <select value={effectName} onchange={(e) => (effectInstance = e.currentTarget.value)}>
                {#each instances as instance (instance.name)}
                  <option value={instance.name}>{instance.name}</option>
                {/each}
              </select>
            </label>
            <div class="buttons">
              <button type="button" onclick={applyEffect}>Set effect clip</button>
              <button
                type="button"
                disabled={effectBefore?.type !== "Effect"}
                onclick={removeEffect}
              >
                Remove
              </button>
            </div>
          </div>
        </details>
      {/if}
      <!-- @req FR-950 -->
      {#if show.palettes.length > 0}
        <details class="script">
          <summary>Palette clip</summary>
          <div class="script-form">
            <label>
              <span>Scene</span>
              <select
                value={paletteSceneName}
                onchange={(e) => (paletteScene = e.currentTarget.value)}
              >
                {#each scenes as scene (scene.name)}
                  <option value={scene.name}>{scene.name}</option>
                {/each}
              </select>
            </label>
            <label>
              <span>Column</span>
              <select
                value={paletteColumnName}
                onchange={(e) => (paletteColumn = e.currentTarget.value)}
              >
                {#each columns as column (column.name)}
                  <option value={column.name}>{column.name}</option>
                {/each}
              </select>
            </label>
            <label>
              <span>Palette</span>
              <select value={palette} onchange={(e) => (paletteName = e.currentTarget.value)}>
                {#each show.palettes as p (p.name)}
                  <option value={p.name}>{p.name}</option>
                {/each}
              </select>
            </label>
            <label>
              <span>Change</span>
              <select
                value={paletteFade ? "Fade" : "Cut"}
                onchange={(e) => (paletteFade = e.currentTarget.value === "Fade")}
              >
                <option value="Cut">Cut</option>
                <option value="Fade">Fade</option>
              </select>
            </label>
            {#if paletteFade}
              <label>
                <span>Seconds</span>
                <input type="number" min="0.1" max="30" step="0.1" bind:value={paletteSeconds} />
              </label>
            {/if}
            <div class="buttons">
              <button type="button" onclick={applyPalette}>Set palette clip</button>
              <button
                type="button"
                disabled={paletteBefore?.type !== "Palette"}
                onclick={removePalette}
              >
                Remove
              </button>
            </div>
          </div>
        </details>
      {/if}
    </div>
  {/if}
</section>

<style>
  .script {
    margin-top: 12px;
  }
  .sub {
    color: var(--muted);
  }
  .script-form {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: end;
  }
  .script-form label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .session {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    min-width: 0;
  }
  .session:not(.phone) {
    margin: 0;
    height: 100%;
    min-height: 0;
    flex: 1;
    gap: 0;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 12px;
  }
  .sgrid {
    display: grid;
    grid-template-columns: 130px repeat(var(--columns), minmax(0, 1fr));
    gap: 6px;
  }
  .colhead {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 48px;
    padding: 0 6px 0 10px;
    border-radius: 8px;
    border: 1px solid var(--line);
    background: var(--surface);
    min-width: 0;
  }
  .colhead .mark {
    width: 10px;
    height: 10px;
    border-radius: 3px;
    flex: none;
  }
  .colhead .plain {
    flex: 1;
    min-width: 0;
    font-size: 14px;
    font-weight: 700;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .colhead small {
    white-space: nowrap;
  }
  .rowhead {
    box-sizing: border-box;
    height: 72px;
    justify-content: flex-start;
    gap: 8px;
    padding: 0 10px;
    border-radius: 8px;
    border-color: var(--line-strong);
    background: var(--surface-2);
    color: var(--text);
    text-align: left;
    white-space: normal;
  }
  .rowhead svg {
    flex: none;
    color: var(--muted);
  }
  .rowhead .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .rowhead .name {
    font-size: 14px;
    font-weight: 700;
  }
  .rowhead.playing {
    border-color: var(--ok);
    background: var(--ok-bg);
  }
  .rowhead.playing svg {
    color: var(--ok);
  }
  .rowhead.waiting {
    border-color: var(--warn-text);
  }
  .rowhead.waiting svg {
    color: var(--warn-text);
  }
  .sgrid .clip {
    position: relative;
    box-sizing: border-box;
    height: 72px;
    width: auto;
    min-width: 0;
    flex-direction: column;
    align-items: stretch;
    justify-content: space-between;
    gap: 0;
    padding: 6px 8px 10px;
    border: 2px solid var(--line);
    border-radius: 8px;
    background: var(--surface-2);
    overflow: hidden;
  }
  .sgrid .clip.playing {
    border-color: var(--ok);
    background: var(--ok-bg);
  }
  .sgrid .clip.waiting {
    border: 2px solid var(--warn-text);
    animation: none;
  }
  .sgrid .clip .top {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .sgrid .clip .state {
    width: 18px;
    height: 18px;
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 4px;
    background: var(--line);
    color: var(--muted);
    font-size: 10px;
  }
  .sgrid .clip.playing .state {
    background: var(--ok);
    color: #0b1210;
  }
  .sgrid .clip.waiting .state {
    background: var(--warn-text);
    color: #0b1210;
    animation: wait 1s steps(2) infinite;
  }
  .sgrid .clip.waiting.still .state {
    animation: none;
  }
  .sgrid .clip .name {
    font-size: 13px;
    font-weight: 700;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sgrid .clip .line {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-label);
    font-weight: 500;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sgrid .clip .bar {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 4px;
    border-radius: 0;
    background: transparent;
  }
  .sgrid .clip .fill {
    background: var(--kind);
  }
  .sgrid .cell {
    height: 72px;
  }
  .stoplabel {
    align-self: center;
    padding-left: 4px;
    font-size: var(--fs-label);
    color: var(--muted);
  }
  .sgrid .stop-column {
    height: 40px;
    background: var(--surface-2);
    border-color: var(--line-strong);
    color: var(--text);
    font-size: var(--fs-small);
    font-weight: 700;
  }
  .sgrid .stop-column:disabled {
    color: var(--faint);
    opacity: 1;
  }
  @media (prefers-reduced-motion: reduce) {
    .sgrid .clip.waiting .state {
      animation: none;
    }
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--pad);
  }
  .beat {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .count {
    min-width: 3.5em;
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    border: 1px solid var(--control-line);
  }
  .dot.first {
    border-color: var(--accent);
  }
  .dot.on {
    background: var(--text);
  }
  .dot.first.on {
    background: var(--accent);
  }
  .field {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: var(--fs-label);
    color: var(--label);
  }
  .field input {
    width: 64px;
  }
  .hint {
    color: var(--muted);
  }
  .name {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .clip {
    flex-direction: column;
    align-items: stretch;
    gap: 3px;
    padding: 4px 8px;
    text-align: left;
  }
  .clip.playing {
    border-color: var(--ok-line);
    background: var(--ok-bg);
  }
  /* Waiting clips are apart from playing and stopped ones (FR-446). */
  .clip.waiting {
    border-color: var(--accent);
    border-style: dashed;
    animation: wait 1s steps(2) infinite;
  }
  .clip.waiting.still {
    animation: none;
  }
  @keyframes wait {
    50% {
      background: var(--accent-bg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .clip.waiting {
      animation: none;
    }
  }
  .wait {
    font-size: var(--fs-label);
    color: var(--accent);
    white-space: normal;
  }
  .phone .wait {
    color: var(--muted);
  }
  .phone .clip.waiting .wait {
    color: var(--accent);
  }
  .bar {
    display: block;
    height: 3px;
    background: var(--line);
    border-radius: 2px;
    overflow: hidden;
  }
  .fill {
    display: block;
    height: 100%;
    background: var(--ok-line);
  }
  .cell {
    box-sizing: border-box;
    min-height: var(--live-h);
    display: flex;
    align-items: center;
    justify-content: center;
    border: 1px dashed var(--line);
    border-radius: 8px;
    font-size: var(--fs-small);
    color: var(--faint);
  }
  .cell.stop {
    color: var(--danger);
    border-color: var(--danger-line);
  }
  .stop-column {
    color: var(--danger);
  }

  /* Phone: scene rows across the width, one column at a time (FR-506, FR-507). */
  .rows {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
  }
  .row-launch {
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
  }
  .phone .row-launch {
    width: 100%;
    min-height: var(--live-h);
    flex-direction: row;
    justify-content: space-between;
  }
  .meta {
    color: var(--muted);
    font-size: var(--fs-small);
  }
  .one-column {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    touch-action: pan-y;
  }
  .column-nav {
    display: flex;
    align-items: center;
    gap: var(--gap);
  }
  .column-nav button {
    min-width: var(--live-h);
    min-height: var(--live-h);
  }
  .column-name {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    font-weight: 600;
  }
  .phone-clips {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--gap);
  }
  .phone .clip,
  .phone .cell {
    width: 100%;
    min-height: var(--live-h);
  }
  .phone .stop-column {
    min-height: var(--live-h);
  }
</style>
