<script lang="ts">
  // The editor of one definition after docs/prototypes/effects/Editor.dc.html:
  // Input, the steps and Output as columns, one lane per row below them, and
  // the test preview, the steps to add and the instances underneath.
  import { untrack } from "svelte";
  import Dialog from "./Dialog.svelte";
  import InstanceDialog from "./InstanceDialog.svelte";
  import LaneGrid from "./LaneGrid.svelte";
  import MapDialog from "./MapDialog.svelte";
  import StepHeader from "./StepHeader.svelte";
  import StepLibrary from "./StepLibrary.svelte";
  import {
    FLASH_WARNING,
    MAX_STEPS,
    STEPS,
    addBuiltin,
    addInput,
    addStep,
    bareBoard,
    dropSettings,
    instancesOf,
    newInstance,
    previewMovers,
    removeOutput,
    setCollapsed,
    summaries,
    testValue,
    unsetCount,
    usesOf,
    type BuiltInChoice,
    type Result,
  } from "../lib/effects";
  import { openMidi } from "../lib/midi";
  import type { ScreenContext } from "../screens/context";
  import type { EffectDefinition } from "../protocol/EffectDefinition";
  import type { LaneType } from "../protocol/LaneType";
  import type { StepKind } from "../protocol/StepKind";
  import type { Drag } from "./drag";
  import "./effects.css";

  let {
    ctx,
    definition,
    values,
    setValue,
  }: {
    ctx: ScreenContext;
    definition: EffectDefinition;
    /** The values of the test sliders, kept over a rename. */
    values: Record<string, number>;
    setValue: (input: string, value: number) => void;
  } = $props();

  const show = $derived(ctx.show);
  const steps = $derived(definition.steps ?? []);
  const widths: Partial<Record<StepKind, number>> = {
    Shape: 220,
    ColourList: 220,
    Map: 220,
    Script: 200,
  };
  const columns = $derived(
    ["210px", ...steps.map((s) => `${widths[s.kind] ?? 200}px`), "210px"].join(" "),
  );

  let message = $state("");
  const refuse = (text: string) => (message = text);
  function save(next: EffectDefinition) {
    message = "";
    ctx.send({ type: "SetEffectDefinition", definition: next });
  }
  function apply(result: Result<EffectDefinition>): boolean {
    if ("error" in result) {
      refuse(result.error);
      return false;
    }
    save(result.value);
    return true;
  }

  let open = $state("");
  const setOpen = (key: string) => (open = key);
  let drag: Drag = $state();
  const setDrag = (next: Drag) => (drag = next);

  // @req FR-811
  const collapsed = $derived(definition.collapsed ?? false);
  function toggleLanes() {
    open = "";
    save(setCollapsed(definition, !collapsed));
  }
  const lines = $derived(summaries(definition));

  // ---- the test run (FR-812)
  // @req FR-825
  const router = $derived(ctx.midi?.router);
  const learning = $derived.by(() => {
    void ctx.midi?.version;
    return router?.learning ?? null;
  });
  const learned = $derived.by(() => {
    void ctx.midi?.version;
    return router?.learned() ?? [];
  });
  async function learn(input: string) {
    if (!router) return refuse("This device has no MIDI.");
    if (!router.attached) {
      const error = await openMidi(
        navigator as Navigator & { requestMIDIAccess?: () => Promise<unknown> },
        router,
      );
      if (error) return refuse(error);
    }
    router.learn(input, (share) => {
      const kind = definition.inputs.find((i) => i.name === input)?.kind;
      if (kind) setValue(input, testValue(kind, share));
    });
  }
  // The links last as long as this editing session.
  $effect(() => () => ctx.midi?.router.forget());
  // Only a change of what is watched is sent, not every report that comes back.
  const connected = $derived(ctx.connected);
  const watched = $derived(JSON.stringify({ definition: definition.name, inputs: values }));
  $effect(() => {
    if (!connected) return;
    const preview = JSON.parse(watched);
    untrack(() => ctx.send({ type: "WatchEffect", preview }));
  });
  $effect(() => () => ctx.send({ type: "WatchEffect", preview: null }));
  const report = $derived(
    ctx.effectPreview?.definition === definition.name ? ctx.effectPreview : undefined,
  );
  const movers = $derived(report ? previewMovers(report, definition) : []);

  // ---- inputs
  let adding = $state(false);
  let inputName = $state("");
  let inputType = $state<"Dmx8" | "Dmx16" | "Number" | "Seconds" | "Beats" | "Switch">("Dmx8");
  let low = $state(0);
  let high = $state(1);
  function addChannel(event: SubmitEvent) {
    event.preventDefault();
    const kind: LaneType =
      inputType === "Number"
        ? { type: "Number", low, high }
        : inputType === "Seconds" || inputType === "Beats"
          ? { type: "Time", unit: inputType }
          : { type: inputType };
    if (apply(addInput(definition, inputName, kind))) {
      adding = false;
      inputName = "";
    }
  }
  function builtin(which: BuiltInChoice) {
    open = "";
    apply(addBuiltin(definition, which));
  }

  // @req FR-808
  let removing = $state("");
  // What is saved instead of removing the lane, when a step stops adding it.
  let without: EffectDefinition | undefined = $state();
  const uses = $derived(removing ? usesOf(definition, removing) : []);
  function removeLane(lane: string) {
    open = "";
    without = undefined;
    if (usesOf(definition, lane).length) removing = lane;
    else confirmRemove(lane);
  }
  function confirmRemove(lane: string) {
    if (without) save(without);
    else ctx.send({ type: "RemoveEffectLane", definition: definition.name, lane, confirmed: true });
    without = undefined;
    removing = "";
  }

  // ---- steps
  let library = $state(false);
  let search = $state("");
  const full = $derived(steps.length >= MAX_STEPS);
  function add(kind: StepKind) {
    library = false;
    if (full) refuse(`an effect has at most ${MAX_STEPS} steps`);
    else save(addStep(definition, kind));
  }
  const kinds = Object.keys(STEPS) as StepKind[];
  const found = (group: string) =>
    kinds.filter(
      (k) =>
        STEPS[k].group === group && STEPS[k].title.toLowerCase().includes(search.toLowerCase()),
    );
  let mapStep: number | undefined = $state();

  // ---- instances (FR-813, FR-960, FR-961)
  const used = $derived(instancesOf(show, definition.name));
  let group = $state("");
  const chosenGroup = $derived(group || (show.groups[0]?.name ?? ""));
  let opened = $state("");
  const instance = $derived(used.find((u) => u.name === opened)?.instance);
  function makeInstance() {
    if (!chosenGroup) return;
    const made = newInstance(show, definition, chosenGroup);
    ctx.send({ type: "SetEffectInstance", instance: made });
    opened = made.name;
  }
  const published = $derived(definition.outputs.filter((o) => o.lane !== null).map((o) => o.name));

  // A click outside closes the open menu.
  function outside(event: PointerEvent) {
    const target = event.target as Element;
    if (open && !target.closest(".fx-menu, [aria-expanded]")) open = "";
  }
</script>

<svelte:window onpointerdown={outside} onkeydown={(e) => e.key === "Escape" && (open = "")} />

<div class="editor">
  <div class="heading">
    <div class="fx-grow">
      <h1>{definition.name} · effect definition</h1>
      <p>
        Change a setting's channel with its ▾ menu, or drag its port chip on the lanes to another
        lane. A lane nobody uses folds away. Output names can be renamed in place.
      </p>
    </div>
    <!-- @req FR-811 -->
    <button type="button" class="fx-sb solid" aria-expanded={!collapsed} onclick={toggleLanes}>
      {collapsed ? "Show lanes" : "Collapse lanes"}
    </button>
    <button type="button" class="fx-sb" onclick={() => (library = true)}>Step library</button>
    <button type="button" class="fx-sb" onclick={() => (library = true)}>+ Add step</button>
  </div>

  {#if message}
    <p class="refused" role="alert">
      {message}
      <button type="button" class="fx-x" aria-label="Close message" onclick={() => (message = "")}>
        ✕
      </button>
    </p>
  {/if}

  <div class="board">
    <div class={["grid", { bare: bareBoard(definition) }]} style:grid-template-columns={columns}>
      <div class="hdc input">
        <div class="t">Input</div>
        <div class="kv">
          <button type="button" class="v dashed" onclick={() => (adding = true)}>+ Channel</button>
          <!-- @req FR-979 -->
          <button
            type="button"
            class="v dashed"
            aria-expanded={open === "builtin"}
            onclick={() => setOpen(open === "builtin" ? "" : "builtin")}
          >
            + Built-in
          </button>
          {#if open === "builtin"}
            <div class="fx-menu builtins">
              <div class="fx-mh">Filled from the show</div>
              <button type="button" class="fx-mi" onclick={() => builtin("Tempo")}>
                Tempo · beats per minute
              </button>
              <button type="button" class="fx-mi" onclick={() => builtin("Fixture")}>
                Fixture · index and count
              </button>
              <button type="button" class="fx-mi" onclick={() => builtin("Position")}>
                Position · 0 to 1 along the order
              </button>
              <button type="button" class="fx-mi" onclick={() => builtin("Before")}>
                Value before the effect
              </button>
            </div>
          {/if}
        </div>
        <div class="note">The test sliders move the preview below, without an instance.</div>
      </div>
      {#each steps as step, place (step.id)}
        <StepHeader
          {definition}
          {place}
          names={show.shown_colours ?? []}
          {open}
          {setOpen}
          {drag}
          {setDrag}
          {save}
          onmap={() => (mapStep = place)}
          confirm={(lane, next) => {
            open = "";
            without = next;
            removing = lane;
          }}
        />
      {/each}
      <div class="hdc output">
        <div class="t">Output</div>
        <div class="note">Publishes {published.join(", ") || "nothing yet"}</div>
        {#each definition.outputs.filter((o) => o.lane === null) as o (o.name)}
          <div class="kv">
            <span class="fx-wb">⚠ {o.name} unset</span>
            <button
              type="button"
              class="fx-x"
              aria-label={`Remove output ${o.name}`}
              onclick={() => save(removeOutput(definition, o.name))}
            >
              ✕
            </button>
          </div>
        {/each}
        <div class="note">
          The names match fixture channels, so a new instance offers to connect them.
        </div>
      </div>
    </div>

    {#if collapsed}
      <!-- @req FR-811 -->
      <div class="grid sums" style:grid-template-columns={columns}>
        {#each lines as line, i (i)}
          <div
            class="sum"
            style:border-color={i === 0
              ? "#2b4a7a"
              : i === lines.length - 1
                ? "#f5a524"
                : "#333b47"}
            style:opacity={line.bypass ? 0.5 : 1}
          >
            <span><em>{line.firstLabel}</em> <span class="first">{line.first}</span></span>
            <span>
              <em>{line.secondLabel}</em>
              <span
                style:color={i === 0 ? "#a0a8b4" : i === lines.length - 1 ? "#f5c26b" : "#3fcf8e"}
              >
                {line.second}
              </span>
            </span>
            {#if line.warn}<span class="warn">⚠ {line.warn}</span>{/if}
          </div>
        {/each}
      </div>
    {:else}
      <LaneGrid
        {definition}
        {columns}
        {report}
        {values}
        {setValue}
        {learn}
        {learning}
        {learned}
        {open}
        {setOpen}
        {drag}
        {setDrag}
        {save}
        {refuse}
        remove={removeLane}
      />
    {/if}
    {#if drag && "lane" in drag && dropSettings(definition, drag.lane).length}
      <p class="hint" role="status">Drop on a highlighted setting to read {drag.lane}.</p>
    {/if}
  </div>

  <div class="legend">
    <span><i style:background="#8ab8ff"></i>DMX</span>
    <span><i style:background="#c792ea"></i>Number</span>
    <span><i style:background="#5fd4c4"></i>Time</span>
    <span><i class="thick"></i>per fixture</span>
    <span>
      ○ input of a step · ● output · grey number: live value of fixture 1 · ⋮⋮ drag to reorder ·
      on/off: bypass · <b>⚠</b> a setting is unset · another type is mapped by range
    </span>
  </div>

  <div class="below">
    <!-- @req FR-812 -->
    <section class="fx-pn preview" aria-label="Test preview">
      <div class="fx-lb">Test preview · 6 movers, in stage order</div>
      <div class="stage">
        <div class="truss"></div>
        <span class="side left">stage left</span><span class="side right">stage right</span>
        {#each movers as m, i (i)}
          <div
            class="mover"
            style:left={`${24 + i * 66 + m.dx * 22}px`}
            style:top={`${66 + m.dy * 44}px`}
            style:background={m.colour}
            style:box-shadow={`0 0 14px ${m.colour}`}
          ></div>
        {/each}
      </div>
      <!-- @req FR-838 -->
      {#if report?.flashing}
        <p class="flash" role="alert">⚠ {FLASH_WARNING}</p>
      {/if}
      <div class="caption">
        Driven by the test sliders and the sources you pick. Nothing is sent to the lights.
      </div>
    </section>

    <section class="fx-pn steps" aria-label="Add step">
      <div class="fx-lb">+ Add step</div>
      <input
        class="fx-field"
        placeholder="Search steps"
        bind:value={search}
        aria-label="Search steps"
      />
      <div class="catalogue">
        {#each ["Make", "Change", "Distribute", "Time", "Script"] as group (group)}
          <b>{group}</b>
          <span>
            {#each found(group) as kind (kind)}
              <button type="button" class="kind" disabled={full} onclick={() => add(kind)}>
                {STEPS[kind].title}{kind === "Script" ? " (formulas)" : ""}
              </button>
            {/each}
          </span>
        {/each}
      </div>
    </section>

    <!-- @req FR-813, FR-960, FR-961 -->
    <section class="fx-pn used" aria-label="Where used">
      <div class="fx-lb">Where used · edits apply to all at once</div>
      {#each used as u (u.name)}
        <button type="button" class="instance" onclick={() => (opened = u.name)}>
          <span>
            <b>{u.name}</b>
            {#if u.warn}<span class="fx-wb">⚠ {u.warn}</span>{/if}
            {#if u.running}<span class="running">running</span>{/if}
          </span>
          {#if u.flashing}<span class="flash">⚠ {FLASH_WARNING}</span>{/if}
          <span>{u.group}: {u.inputs}</span>
          <span class="to">{u.outputs}</span>
        </button>
      {:else}
        <p class="caption">No instance yet. Make one to use the effect on a group.</p>
      {/each}
      <div class="fx-row">
        <select
          class="fx-field"
          aria-label="Group of the new instance"
          value={chosenGroup}
          onchange={(e) => (group = e.currentTarget.value)}
        >
          {#each show.groups as g (g.name)}
            <option value={g.name}>{g.name}</option>
          {/each}
        </select>
        <button type="button" class="fx-sb" disabled={!chosenGroup} onclick={makeInstance}>
          + Instance
        </button>
        {#if !chosenGroup}<span class="caption">Make a group in Setup first.</span>{/if}
      </div>
    </section>
  </div>
</div>

{#if adding}
  <Dialog title="New input" close={() => (adding = false)}>
    <!-- @req FR-801 -->
    <form onsubmit={addChannel}>
      <label>
        Name
        <input bind:value={inputName} required />
      </label>
      <label>
        Type
        <select bind:value={inputType}>
          <option value="Dmx8">DMX 8</option>
          <option value="Dmx16">DMX 16</option>
          <option value="Number">Number</option>
          <option value="Seconds">Time in seconds</option>
          <option value="Beats">Time in beats</option>
          <option value="Switch">Switch</option>
        </select>
      </label>
      {#if inputType === "Number"}
        <div class="fx-row">
          <label>Lowest<input type="number" step="any" bind:value={low} /></label>
          <label>Highest<input type="number" step="any" bind:value={high} /></label>
        </div>
      {/if}
      {#if message}<p class="refused">{message}</p>{/if}
      <button type="submit">Add input</button>
    </form>
  </Dialog>
{/if}

{#if removing}
  <!-- @req FR-808 -->
  <Dialog title={`Remove ${removing}?`} close={() => (removing = "")}>
    <p>{removing} is used by:</p>
    <ul>
      {#each uses as use (use)}
        <li>{use}</li>
      {/each}
    </ul>
    <p>
      Each use becomes “unset”: settings use their fixed value and outputs publish nothing until a
      source is picked.
    </p>
    <div class="fx-row">
      <span class="fx-grow"></span>
      <button type="button" onclick={() => (removing = "")}>Cancel</button>
      <button type="button" class="danger" onclick={() => confirmRemove(removing)}>Remove</button>
    </div>
  </Dialog>
{/if}

{#if library}
  <StepLibrary {add} {full} close={() => (library = false)} />
{/if}

{#if mapStep !== undefined && steps[mapStep]?.kind === "Map"}
  <MapDialog {definition} place={mapStep} {save} close={() => (mapStep = undefined)} />
{/if}

{#if instance}
  <InstanceDialog {ctx} {definition} {instance} close={() => (opened = "")} />
{/if}

{#if unsetCount(definition)}
  <span class="sr" role="status">{unsetCount(definition)} unset in this effect</span>
{/if}

<style>
  .editor {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: max-content;
  }
  .heading {
    display: flex;
    align-items: flex-end;
    gap: 10px;
    max-width: 1320px;
  }
  h1 {
    margin: 0;
    font-size: 26px;
    font-weight: 700;
  }
  .heading p {
    margin: 6px 0 0;
    font-size: 14px;
    color: var(--muted);
  }
  .refused {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    color: var(--warn-text);
    font-size: 13px;
  }
  .board {
    display: flex;
    flex-direction: column;
  }
  .grid {
    display: grid;
    column-gap: 12px;
  }
  .hdc {
    position: relative;
    min-height: 184px;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 10px 12px;
    border: 1px solid var(--line-strong);
    border-bottom: 0;
    border-radius: 10px 10px 0 0;
    background: var(--surface-2);
  }
  .hdc.input {
    border-color: #2b4a7a;
  }
  .hdc.output {
    border-color: var(--warn);
  }
  /* No lanes and no summaries: the cards close themselves. */
  .grid.bare > :global(.hdc) {
    border-bottom: 1px solid var(--line-strong);
    border-radius: 10px;
  }
  .grid.bare > .hdc.input {
    border-bottom-color: #2b4a7a;
  }
  .grid.bare > .hdc.output {
    border-bottom-color: var(--warn);
  }
  .t {
    display: flex;
    align-items: center;
    height: 24px;
    font-size: 14px;
    font-weight: 700;
  }
  .kv {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    min-height: 28px;
    font-size: 12px;
    color: var(--muted);
  }
  .note {
    font-size: 12px;
    line-height: 1.4;
    color: var(--muted);
  }
  .v {
    height: 22px;
    min-height: 22px;
    padding: 0 7px;
    border: 1px dashed var(--line-strong);
    border-radius: 6px;
    background: var(--bg);
    color: var(--muted);
    font-size: 12px;
    font-weight: 500;
  }
  .builtins {
    left: 0;
    top: 30px;
    width: 230px;
  }
  .sum {
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 8px 12px 10px;
    border: 1px solid;
    border-top: 1px dashed var(--line);
    border-radius: 0 0 10px 10px;
    background: var(--surface-2);
    font-size: 12px;
    line-height: 1.4;
  }
  .sum em {
    font-style: normal;
    color: var(--faint);
  }
  .first {
    color: var(--accent-text);
  }
  .warn {
    color: var(--warn-text);
  }
  .hint {
    margin: 6px 0 0;
    font-size: 12px;
    color: var(--accent-text);
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 20px;
    max-width: 1320px;
    font-size: 12px;
    color: var(--muted);
  }
  .legend span {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .legend i {
    width: 26px;
    height: 2px;
  }
  .legend i.thick {
    height: 4px;
    background: var(--muted);
  }
  .legend b {
    color: var(--warn-text);
  }
  .below {
    display: flex;
    align-items: stretch;
    gap: 16px;
    width: 1320px;
  }
  .preview {
    width: 440px;
  }
  .steps {
    width: 400px;
  }
  .used {
    flex: 1;
    min-width: 0;
  }
  .stage {
    position: relative;
    height: 150px;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg);
  }
  .truss {
    position: absolute;
    left: 12px;
    right: 12px;
    top: 14px;
    height: 3px;
    background: var(--line);
  }
  .side {
    position: absolute;
    bottom: 6px;
    font-size: 10px;
    color: #5e6673;
  }
  .side.left {
    left: 12px;
  }
  .side.right {
    right: 12px;
  }
  .mover {
    position: absolute;
    width: 16px;
    height: 16px;
    border-radius: 8px;
  }
  .caption {
    margin: 0;
    font-size: 12px;
    color: var(--faint);
  }
  .catalogue {
    display: grid;
    grid-template-columns: 84px minmax(0, 1fr);
    row-gap: 6px;
    font-size: 12px;
  }
  .catalogue b {
    color: var(--muted);
    line-height: 24px;
  }
  .catalogue span {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
  }
  .kind {
    height: 24px;
    min-height: 24px;
    padding: 0 5px;
    border: 0;
    border-radius: 5px;
    background: none;
    color: var(--label);
    font-size: 12px;
    font-weight: 500;
  }
  .kind:hover:not(:disabled) {
    background: var(--accent-bg);
  }
  .instance {
    height: auto;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: 4px 6px;
    border: 1px solid transparent;
    background: none;
    color: var(--label);
    font-size: 12px;
    font-weight: 400;
    line-height: 1.5;
    text-align: left;
    white-space: normal;
  }
  .instance b {
    color: var(--text);
  }
  .to {
    color: var(--warn-text);
  }
  .running {
    color: var(--ok);
  }
  .flash {
    margin: 0;
    font-size: 12px;
    color: var(--warn-text);
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  ul {
    margin: 0;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
