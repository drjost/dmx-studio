<script lang="ts">
  // Animations: create one from a preset, edit it while it runs, start and
  // stop it, add it to a scene, and the speed master (US-011, US-040 to
  // US-047). The editor sends the complete animation (ADR-0048).
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { State } from "./protocol/State";
  import {
    createTapTempo,
    cycleFromBpm,
    flashWarning,
    fromPreset,
    fromWire,
    PRESETS,
    SPREAD_ORDERS,
    speedText,
    toWire,
    type Animation,
  } from "./lib/animations";

  let {
    show,
    selection,
    send,
  }: { show: State; selection: number[]; send: (message: ClientMessage) => void } = $props();

  let preset = $state(PRESETS[0]!);
  let draft: Animation | undefined = $state();
  let nextId = $state(1);
  let scene = $state("");
  const tempo = createTapTempo();

  const running = $derived(show.animations ?? []);
  const isRunning = $derived(draft !== undefined && running.some((a) => a.name === draft!.name));
  const speed = $derived(draft ? speedText(draft.cycle) : undefined);
  // @req FR-043
  const warn = $derived(draft !== undefined && flashWarning(draft));

  // @req FR-114, FR-103, FR-113
  function create() {
    const group = show.groups[0]?.name ?? "";
    draft = { ...fromPreset(preset, selection.length > 0 ? "" : group, nextId) };
    draft.fixtures = [...selection];
    nextId += 1;
  }

  function edit(name: string) {
    const wire = running.find((a) => a.name === name);
    if (wire) {
      draft = fromWire(wire, nextId, true);
      nextId += 1;
    }
  }

  // Every change of a running animation shows at once (FR-115).
  // @req FR-019, FR-115
  function changed() {
    // After the bindings of the same event have stored the new value.
    queueMicrotask(() => {
      if (draft && isRunning) send({ type: "UpdateAnimation", animation: toWire(draft) });
    });
  }

  // @req FR-016, FR-113
  function start() {
    if (draft) send({ type: "StartAnimation", animation: toWire(draft) });
  }

  // @req FR-020, FR-113
  function stop(name: string) {
    send({ type: "StopAnimation", name });
  }

  // @req FR-104
  function setBpm(event: Event) {
    const bpm = Number((event.target as HTMLInputElement).value);
    if (draft && bpm > 0) {
      draft.cycle = cycleFromBpm(bpm);
      changed();
    }
  }

  // @req FR-105
  function tap() {
    const cycle = tempo.tap(performance.now());
    if (draft && cycle !== null) {
      draft.cycle = cycle;
      changed();
    }
  }

  // @req FR-442
  function addToScene() {
    if (draft && scene !== "") {
      send({ type: "AddSceneAnimation", scene, animation: toWire(draft) });
    }
  }

  function steps(event: Event) {
    if (!draft) return;
    draft.steps = (event.target as HTMLInputElement).value
      .split(",")
      .map((s) => s.trim())
      .filter((s) => s !== "");
    changed();
  }

  // @req FR-106
  function speedMaster(event: Event) {
    send({ type: "SetSpeedMaster", level: Number((event.target as HTMLInputElement).value) });
  }
</script>

<section>
  <h2>Animations</h2>
  <div class="toolbar">
    <label>
      Preset
      <select bind:value={preset}>
        {#each PRESETS as p (p)}
          <option value={p}>{p}</option>
        {/each}
      </select>
    </label>
    <button type="button" onclick={create}>New animation</button>
    <label class="fader master">
      <span>Speed master</span>
      <input
        type="range"
        min="0"
        max="200"
        step="5"
        value={show.speed_master ?? 100}
        oninput={speedMaster}
      />
      <output>{Math.round(show.speed_master ?? 100)} %</output>
    </label>
  </div>

  {#if running.length > 0}
    <ul class="list running" aria-label="Running animations">
      {#each running as a (a.name)}
        <li>
          <button class="pick" onclick={() => edit(a.name)}>
            <span class="grow">{a.name}</span>
            <span class="meta">{"Group" in a.target ? a.target.Group : "selection"}</span>
          </button>
          <button class="danger" onclick={() => stop(a.name)}>Stop</button>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="empty">No animation runs. Choose a preset and create one.</p>
  {/if}

  {#if draft}
    <div class="editor" role="group" aria-label="Animation editor">
      <div class="row">
        <label class="wide">
          Name <input bind:value={draft.name} disabled={isRunning} />
        </label>
        <label>
          Runs on
          <select bind:value={draft.group} onchange={changed}>
            <option value="">{draft.fixtures?.length ?? 0} selected fixtures</option>
            {#each show.groups as g (g.name)}
              <option value={g.name}>group {g.name}</option>
            {/each}
          </select>
        </label>
        {#if draft.group === ""}
          <button
            type="button"
            disabled={selection.length === 0}
            onclick={() => {
              draft!.fixtures = [...selection];
              changed();
            }}
          >
            Use selection
          </button>
        {/if}
      </div>

      <div class="row">
        {#if draft.kind === "colour"}
          <label class="wide">
            Steps
            <input
              value={draft.steps.join(", ")}
              placeholder="#ff0000, Warm/Amber"
              onchange={steps}
            />
          </label>
          <label class="number">
            Transition
            <input
              type="number"
              min="0"
              max="1"
              step="0.1"
              bind:value={draft.transition}
              onchange={changed}
            />
          </label>
        {:else}
          <label>
            Pattern
            <select bind:value={draft.shape} onchange={changed}>
              {#if draft.kind === "move"}
                <option value="circle">circle</option>
                <option value="figure eight">figure eight</option>
                <option value="line">line</option>
              {:else}
                <option value="sine">sine</option>
                <option value="sawtooth">sawtooth</option>
                <option value="triangle">triangle</option>
                <option value="square">square</option>
              {/if}
            </select>
          </label>
        {/if}
        <label>
          Mode
          <select bind:value={draft.mode} onchange={changed}>
            <option value="relative">relative</option>
            <option value="absolute">absolute</option>
          </select>
        </label>
      </div>

      <label class="fader">
        <span>Size</span>
        <input type="range" min="0" max="100" step="1" bind:value={draft.size} oninput={changed} />
        <output>{Math.round(draft.size)} %</output>
      </label>

      <div class="row">
        <label class="number">
          Cycle (s)
          <input type="number" min="0.05" step="0.05" bind:value={draft.cycle} onchange={changed} />
        </label>
        <label class="number">
          BPM
          <input
            type="number"
            min="1"
            step="1"
            value={speed?.bpm.split(" ")[0]}
            onchange={setBpm}
          />
        </label>
        <button type="button" onclick={tap}>Tap</button>
        <span class="meta">{speed?.seconds} · {speed?.bpm}</span>
      </div>
      {#if warn}
        <!-- @req FR-043 -->
        <p class="warning" role="alert">
          More than 3 flashes per second can trigger seizures in people with photosensitive
          epilepsy.
        </p>
      {/if}

      <div class="row">
        <label class="number">
          Spread
          <input
            type="number"
            min="0"
            max="1"
            step="0.05"
            bind:value={draft.spread}
            onchange={changed}
          />
        </label>
        <label>
          Order
          <select bind:value={draft.order} onchange={changed}>
            {#each SPREAD_ORDERS as o (o)}
              <option value={o}>{o}</option>
            {/each}
          </select>
        </label>
        <label class="number">
          Fade in (s)
          <input type="number" min="0" step="0.1" bind:value={draft.fadeIn} onchange={changed} />
        </label>
        <label class="number">
          Fade out (s)
          <input type="number" min="0" step="0.1" bind:value={draft.fadeOut} onchange={changed} />
        </label>
      </div>

      <div class="row actions">
        {#if isRunning}
          <button type="button" class="danger" onclick={() => stop(draft!.name)}>Stop</button>
        {:else}
          <button type="button" class="primary" onclick={start}>Start</button>
        {/if}
        <label>
          Scene
          <select bind:value={scene}>
            <option value="" disabled>choose …</option>
            {#each show.scenes as s (s.name)}
              <option value={s.name}>{s.name}</option>
            {/each}
          </select>
        </label>
        <button type="button" disabled={scene === ""} onclick={addToScene}>Add to scene</button>
        <button type="button" onclick={() => (draft = undefined)}>Close</button>
      </div>
    </div>
  {/if}
</section>

<style>
  /* Shared tokens and base styles: app.css (ADR-0042). */
  .editor {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    margin-top: var(--gap);
    padding: var(--pad);
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--gap);
  }
  .wide {
    flex: 1 1 9rem;
  }
  .number input {
    width: 5rem;
  }
  .master {
    flex: 1 1 12rem;
  }
  .pick {
    flex: 1;
    min-width: 0;
    justify-content: space-between;
    gap: var(--pad);
    padding: 0;
    background: transparent;
    border: 0;
    text-align: left;
  }
  .pick:hover:not(:disabled) .grow {
    color: var(--accent);
  }
  .running li > button:not(.pick) {
    min-height: 24px;
    padding: 0 8px;
    font-size: var(--fs-small);
  }
  .warning {
    margin: 0;
    padding: var(--gap) var(--pad);
    color: var(--danger);
    background: var(--danger-bg);
    border: 1px solid var(--danger-line);
    border-radius: var(--radius);
    font-size: var(--fs-small);
  }
  .meta {
    color: var(--muted);
    font-size: var(--fs-small);
  }
</style>
