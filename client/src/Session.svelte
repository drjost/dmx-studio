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
    columnChain,
    columnState,
    columnsOf,
    launchMessage,
    launchRowMessage,
    launchable,
    lengthLabel,
    progress,
    quantiseMessage,
    refreshMs,
    SCRIPT_ATTRIBUTES,
    scriptCell,
    setClipMessage,
    rowState,
    sessionOf,
    tempoOf,
    stepColumn,
    stopColumnMessage,
    swipeStep,
    tempoMessage,
    waitText,
  } from "./lib/session";
  import { formulaPlot, setMacroMessage, STARTING_FORMULA } from "./lib/chains";
  import { formulaError } from "./lib/expression";
  import type { Attribute } from "./protocol/Attribute";
  import type { Layer } from "./protocol/Layer";

  let {
    show,
    send,
    phone,
    openChain,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    phone: boolean;
    /** Opens the chain of a column on the Animations page (FR-457). */
    openChain: (column: string) => void;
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

  let selected: string | undefined = $state();
  const chainColumn = $derived(columns.find((c) => c.name === selected));
  const chain = $derived(chainColumn ? columnChain(show, chainColumn) : undefined);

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

  // ---- script clip (FR-442) ------------------------------------------------
  let scriptScene = $state("");
  let scriptColumn = $state("");
  let scriptText = $state(STARTING_FORMULA);
  let scriptAttribute: Attribute = $state("Intensity");
  let scriptLayer: Layer = $state("Absolute");
  const scriptSceneName = $derived(scriptScene || scenes[0]?.name || "");
  const scriptColumnName = $derived(scriptColumn || columns[0]?.name || "");
  const scriptTarget = $derived(scenes.find((s) => s.name === scriptSceneName));
  const scriptBefore = $derived(
    (() => {
      const cell = scriptTarget?.clips?.[scriptColumnName];
      return cell?.type === "Clip" ? cell.script : undefined;
    })(),
  );
  const scriptMessage = $derived(formulaError(scriptText));
  const scriptPlot = $derived(
    formulaPlot(
      formulaError(scriptText) === "" ? scriptText : (scriptBefore?.last_valid ?? scriptText),
      show.groups.find((g) => g.name === scriptColumnName)?.fixtures.length ?? 1,
      bpm,
      48,
    ),
  );

  // @req FR-442, FR-494
  function applyScript() {
    if (!scriptSceneName || !scriptColumnName) return;
    if (scriptMessage !== "" && !scriptBefore) return;
    send(
      setClipMessage(
        scriptSceneName,
        scriptColumnName,
        scriptCell(scriptBefore, scriptText, scriptAttribute, scriptLayer),
      ),
    );
  }

  function removeScript() {
    if (scriptSceneName && scriptColumnName)
      send(setClipMessage(scriptSceneName, scriptColumnName, null));
  }

  function plotLine(points: (number | null)[]): string {
    return points
      .map((v, k) =>
        v === null ? "" : `${((k / 47) * 240).toFixed(1)},${(60 - v * 60).toFixed(1)}`,
      )
      .filter(Boolean)
      .join(" ");
  }

  function title(column: ColumnState, scene: Scene): string {
    const cell = cellOf(show, scene, column);
    const wait = waitText(column, scene.name);
    return [`${scene.name} in ${column.name}`, lengthLabel(cell), wait].filter(Boolean).join(" · ");
  }
</script>

{#snippet clip(column: ColumnState, scene: Scene)}
  {const cell = $derived(cellOf(show, scene, column))}
  {const state = $derived(clipState(column, scene.name))}
  {#if launchable(cell)}
    <!-- @req FR-442, FR-445, FR-446, FR-452, FR-453, FR-523 -->
    <button
      type="button"
      class={["clip", cell.kind, state, { still: reduced }]}
      title={title(column, scene)}
      aria-label={title(column, scene)}
      onclick={() => launch(column, scene)}
    >
      <span class="name">{phone ? scene.name : lengthLabel(cell)}</span>
      {#if state === "waiting"}
        <span class="wait">{waitText(column, scene.name)}</span>
      {:else if phone}
        <span class="wait">{lengthLabel(cell)}</span>
      {/if}
      <span class="bar" aria-hidden="true">
        <span
          class="fill"
          style:width={`${Math.round(progress(session, bpm, column, scene.name, cell, now) * 100)}%`}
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
    <!-- @req FR-440, FR-441, FR-454 -->
    <div class="grid-wrap">
      <table class="grid">
        <thead>
          <tr>
            <th scope="col" class="corner">Scenes</th>
            {#each columns as column (column.name)}
              <th scope="col">
                <!-- @req FR-457 -->
                <button
                  type="button"
                  class={["column-head", { selected: selected === column.name }]}
                  aria-pressed={selected === column.name}
                  onclick={() => (selected = selected === column.name ? undefined : column.name)}
                >
                  <span class="name">{column.name}</span>
                  <small>{column.group ? "" : "free · "}{columnState(column)}</small>
                </button>
              </th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each scenes as scene (scene.name)}
            <tr>
              <th scope="row">
                <!-- @req FR-448 -->
                <button
                  type="button"
                  class="row-launch"
                  onclick={() => send(launchRowMessage(scene.name))}
                >
                  <span class="name">▶ {scene.name}</span>
                  <small>{rowState(show, scene)}</small>
                </button>
              </th>
              {#each columns as column (column.name)}
                <td>{@render clip(column, scene)}</td>
              {/each}
            </tr>
          {/each}
          <tr>
            <th scope="row" class="corner"></th>
            {#each columns as column (column.name)}
              <td>
                <!-- @req FR-450 -->
                <button
                  type="button"
                  class="stop-column"
                  disabled={column.playing === null && column.queued === null}
                  aria-label="Stop {column.name}"
                  onclick={() => send(stopColumnMessage(column.name))}
                >
                  ■
                </button>
              </td>
            {/each}
          </tr>
        </tbody>
      </table>
    </div>
    {#if chainColumn && chain}
      <!-- @req FR-457 -->
      <div class="chain" aria-label="Chain of {chainColumn.name}">
        <span class="device clip-slot">
          <small>Clip</small>
          {chain.clip ?? "nothing plays"}
        </span>
        {#each chain.animations as name (name)}
          <span class="arrow" aria-hidden="true">→</span>
          <span class="device"><small>Animation</small>{name}</span>
        {/each}
        {#each chain.devices as name, i (i)}
          <span class="arrow" aria-hidden="true">→</span>
          <span class="device"><small>Device</small>{name}</span>
        {/each}
        <span class="arrow" aria-hidden="true">→</span>
        <span class="device">
          <small>Fixtures</small>
          {chain.fixtures.length > 0 ? chain.fixtures.join(", ") : "what its devices act on"}
        </span>
        <div class="macros">
          <small>Macros</small>
          {#each chain.macros as macro (macro.name)}
            <label class="macro">
              <span>{macro.name}</span>
              <input
                type="range"
                min="0"
                max="100"
                value={macro.value}
                oninput={(e) =>
                  send(
                    setMacroMessage(
                      chainColumn.name,
                      macro.name,
                      Number((e.target as HTMLInputElement).value),
                    ),
                  )}
              />
            </label>
          {:else}
            <span>none yet</span>
          {/each}
        </div>
        <button type="button" onclick={() => openChain(chainColumn.name)}>
          Open in Animations
        </button>
      </div>
    {/if}
    <!-- @req FR-442, FR-494, FR-497 -->
    <details class="script">
      <summary>Script clip</summary>
      <div class="script-form">
        <label>
          <span>Scene</span>
          <select bind:value={scriptScene}>
            {#each scenes as scene (scene.name)}
              <option value={scene.name}>{scene.name}</option>
            {/each}
          </select>
        </label>
        <label>
          <span>Column</span>
          <select bind:value={scriptColumn}>
            {#each columns as column (column.name)}
              <option value={column.name}>{column.name}</option>
            {/each}
          </select>
        </label>
        <label>
          <span>Drives</span>
          <select bind:value={scriptAttribute}>
            {#each SCRIPT_ATTRIBUTES as attribute (attribute)}
              <option value={attribute}>{attribute}</option>
            {/each}
          </select>
        </label>
        <label>
          <span>Mode</span>
          <select bind:value={scriptLayer}>
            <option value="Absolute">Replaces</option>
            <option value="Relative">Adds</option>
          </select>
        </label>
        <label class="formula">
          <span>Formula</span>
          <input
            type="text"
            spellcheck="false"
            autocomplete="off"
            maxlength="256"
            bind:value={scriptText}
            aria-invalid={scriptMessage !== ""}
            aria-describedby="script-message"
          />
        </label>
        <p id="script-message" class={["message", { error: scriptMessage !== "" }]}>
          {scriptMessage || "Variables t, beat, i, n, value; t and beat count from the launch."}
        </p>
        <svg viewBox="0 0 240 60" role="img" aria-label="Formula over 2 bars, one line per fixture">
          {#each scriptPlot.lines as points, i (i)}
            <polyline points={plotLine(points)} class="plot" />
          {/each}
        </svg>
        <div class="buttons">
          <button type="button" onclick={applyScript}>Set script clip</button>
          <button type="button" disabled={!scriptBefore} onclick={removeScript}>Remove</button>
        </div>
      </div>
    </details>
  {/if}
</section>

<style>
  .script {
    margin-top: 12px;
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
  .script-form .formula {
    flex: 1 1 100%;
  }
  .script-form input[type="text"] {
    font-family: ui-monospace, "Cascadia Mono", Menlo, monospace;
    min-height: var(--cell-h, 44px);
  }
  .script-form .message {
    flex: 1 1 100%;
    margin: 0;
    font-size: 0.85em;
  }
  .script-form .message.error {
    color: var(--danger);
  }
  .script-form svg {
    width: 240px;
    background: var(--surface-2);
    border-radius: var(--radius);
  }
  .script-form .plot {
    fill: none;
    stroke: var(--accent);
    stroke-width: 1.5;
  }

  .session {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    min-width: 0;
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
  .grid-wrap {
    overflow-x: auto;
  }
  .grid {
    border-collapse: separate;
    border-spacing: var(--gap);
  }
  .grid th,
  .grid td {
    padding: 0;
    vertical-align: top;
  }
  .grid button,
  .cell {
    box-sizing: border-box;
    width: 132px;
    min-height: var(--live-h);
  }
  .column-head,
  .row-launch {
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
  }
  .column-head.selected {
    border-color: var(--accent);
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
    display: flex;
    align-items: center;
    justify-content: center;
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius);
    font-size: var(--fs-label);
    color: var(--muted);
  }
  .cell.stop {
    color: var(--danger);
    border-color: var(--danger-line);
  }
  .stop-column {
    color: var(--danger);
  }
  .chain {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--gap);
    padding: var(--gap);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .device,
  .macros {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px 8px;
    border: 1px solid var(--control-line);
    border-radius: var(--radius);
  }
  .clip-slot {
    border-color: var(--ok-line);
  }
  .macro {
    display: flex;
    align-items: center;
    gap: var(--gap);
    font-size: var(--fs-small);
  }
  .arrow {
    color: var(--muted);
  }

  /* Phone: scene rows across the width, one column at a time (FR-506, FR-507). */
  .rows {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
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
