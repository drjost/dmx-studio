<script lang="ts">
  import { cssColour } from "../lib/palettes";
  // The header card of one step (Editor.dc.html): title with drag handle,
  // warnings and bypass, then one row per setting with its source picker.
  import Thumbnail from "./Thumbnail.svelte";
  import {
    MAX_RANDOM_WRITES,
    STEPS,
    addWrite,
    addedByWrite,
    chooseWrite,
    fixedText,
    fixedValue,
    freeName,
    lanesAt,
    moveStep,
    patchStep,
    promoteSetting,
    removeStep,
    removeWrite,
    response,
    setFixed,
    setSource,
    setWrite,
    sourceOptions,
    stepWarnings,
    toggleBypass,
    usesOf,
    writeOptions,
    type SettingSpec,
  } from "../lib/effects";
  import { laneMenuBuiltins, withBuiltinSource } from "../lib/effectscreen";
  import type { EffectDefinition } from "../protocol/EffectDefinition";
  import type { PaletteColour } from "../protocol/PaletteColour";
  import type { Step } from "../protocol/Step";
  import type { Drag } from "./drag";

  let {
    definition,
    place,
    folded,
    onfold,
    names,
    open,
    setOpen,
    drag,
    setDrag,
    save,
    onmap,
    confirm,
  }: {
    definition: EffectDefinition;
    place: number;
    /** Shown as a narrow column (FR-1002). */
    folded: boolean;
    onfold: () => void;
    /** Each colour name with the colour it shows. */
    names: PaletteColour[];
    /** The menu that is open anywhere in the editor. */
    open: string;
    setOpen: (key: string) => void;
    drag: Drag;
    setDrag: (drag: Drag) => void;
    save: (next: EffectDefinition) => void;
    onmap: () => void;
    /** Asks before a change that takes away a lane in use (FR-808). */
    confirm: (lane: string, next: EffectDefinition) => void;
  } = $props();

  const step = $derived(definition.steps![place]!);
  const info = $derived(STEPS[step.kind]);
  const warnings = $derived(stepWarnings(definition, place));
  const count = $derived(definition.steps!.length);

  const key = (name: string) => `${step.id}:${name}`;
  const toggle = (name: string) => setOpen(open === key(name) ? "" : key(name));
  const change = (next: EffectDefinition) => {
    setOpen("");
    save(next);
  };

  // @req FR-807
  const droppable = $derived(
    drag !== undefined &&
      "lane" in drag &&
      lanesAt(definition, place).some((l) => l.name === (drag as { lane: string }).lane),
  );
  function dropOn(event: DragEvent, setting: string) {
    if (!droppable || !drag || !("lane" in drag)) return;
    event.preventDefault();
    change(setSource(definition, place, setting, drag.lane));
    setDrag(undefined);
  }

  function text(spec: SettingSpec): string {
    const source = step.settings?.[spec.name];
    if (source?.lane !== undefined) return `← ${source.lane}`;
    return source?.unset ? "<unset>" : fixedText(step, spec);
  }

  // @req FR-932
  const nameOf = (entry: Step): string | undefined =>
    "Name" in entry ? entry.Name : "Palette" in entry ? entry.Palette.colour : undefined;
  const swatch = (entry: Step): string => {
    const colour =
      "Colour" in entry ? entry.Colour : names.find((c) => c.name === nameOf(entry))?.colour;
    if (!colour) return "transparent";
    const part = (v: number) => Math.round(v * 2.55);
    return `rgb(${part(colour.red)},${part(colour.green)},${part(colour.blue)})`;
  };
  const colours = $derived(step.colours ?? []);
  const values = $derived(step.values ?? []);
  const putColours = (next: Step[]) => save(patchStep(definition, place, { colours: next }));
  const putValues = (next: number[]) => save(patchStep(definition, place, { values: next }));
  let added = $state(cssColour({ red: 100, green: 23.1, blue: 18.8 }));
  function addColour() {
    const part = (at: number) => Math.round((parseInt(added.slice(at, at + 2), 16) / 255) * 100);
    putColours([...colours, { Colour: { red: part(1), green: part(3), blue: part(5) } }]);
  }

  // ---- formulas of a Script step (FR-832, FR-833)
  function putFormula(index: number, value: string) {
    const writes = step.writes.map((w, k) =>
      k === index ? { ...w, formula: { ...w.formula!, text: value } } : w,
    );
    save(patchStep(definition, place, { writes }));
  }
  function addFormula() {
    const taken = lanesAt(definition, definition.steps!.length).map((l) => l.name);
    const lane = freeName(taken, "Script");
    const writes = [...step.writes, { lane, new: true, formula: { text: "0", last_valid: "0" } }];
    save(patchStep(definition, place, { writes }));
  }

  // @req FR-918
  function changeWrite(index: number, next: EffectDefinition) {
    const gone = addedByWrite(definition, place, index);
    if (next !== definition && gone !== null && usesOf(definition, gone).length) {
      confirm(gone, next);
    } else change(next);
  }

  // @req FR-800
  function startMove(event: DragEvent) {
    event.dataTransfer?.setData("text/plain", "step");
    setDrag({ move: place });
  }
  function dragOver(event: DragEvent) {
    if (drag && "move" in drag) event.preventDefault();
  }
  function drop(event: DragEvent) {
    if (!drag || !("move" in drag)) return;
    event.preventDefault();
    change(moveStep(definition, drag.move, place));
    setDrag(undefined);
  }
  function nudge(event: KeyboardEvent) {
    const to = event.key === "ArrowLeft" ? place - 1 : event.key === "ArrowRight" ? place + 1 : -1;
    if (to < 0 || to >= count) return;
    event.preventDefault();
    save(moveStep(definition, place, to));
  }
</script>

{#snippet warned()}
  {#if warnings.length}
    <!-- @req FR-808 -->
    <span class="fx-wb" title={warnings.join(", ")}>⚠ {warnings.length}</span>
  {/if}
{/snippet}

<div
  class={["hdc", { off: step.bypass && !folded, slim: folded }]}
  role="group"
  aria-label={`Step ${place + 1} ${info.title}`}
  ondragover={dragOver}
  ondrop={drop}
>
  {#if folded}
    <!-- @req FR-1002 -->
    <button
      type="button"
      class="strip"
      draggable="true"
      aria-expanded="false"
      aria-label={`Open step ${place + 1} ${info.title}`}
      title={`${info.title}: open`}
      onclick={onfold}
      onkeydown={nudge}
      ondragstart={startMove}
      ondragend={() => setDrag(undefined)}
    >
      <b>{place + 1}</b>
      <span class={["pw", { off: step.bypass }]}>{step.bypass ? "off" : "on"}</span>
      {@render warned()}
      <span class="name">{info.title}</span>
    </button>
  {:else}
    {@render card()}
  {/if}
</div>

{#snippet card()}
  <div class="t">
    <button
      type="button"
      class="grip"
      draggable="true"
      aria-label={`Move step ${place + 1}, drag or use the arrow keys`}
      onkeydown={nudge}
      ondragstart={startMove}
      ondragend={() => setDrag(undefined)}
    >
      ⋮⋮
    </button>
    <span class="title">{place + 1} · {info.title}</span>
    <span class="fx-grow"></span>
    {@render warned()}
    <!-- @req FR-810 -->
    <button
      type="button"
      class={["pw", { off: step.bypass }]}
      aria-label={`Bypass ${info.title}`}
      aria-pressed={step.bypass === true}
      onclick={() => save(toggleBypass(definition, place))}
    >
      {step.bypass ? "off" : "on"}
    </button>
    <!-- @req FR-1002 -->
    <button
      type="button"
      class="fx-x"
      aria-label={`Fold step ${place + 1} ${info.title}`}
      title="Fold this step"
      onclick={onfold}
    >
      ⇤
    </button>
    <button
      type="button"
      class="fx-x"
      aria-label={`Remove step ${place + 1}`}
      onclick={() => change(removeStep(definition, place))}
    >
      ✕
    </button>
  </div>

  {#if response(step, 0) !== null}
    <div class="kv">
      Response
      {#if step.kind === "Map"}
        <button type="button" class="curve" onclick={onmap} aria-label="Edit the curve">
          <Thumbnail {step} /> Edit
        </button>
      {:else}
        <Thumbnail {step} />
      {/if}
    </div>
  {/if}

  {#if step.kind === "ColourList"}
    <div class="kv">
      Colours
      <button type="button" class="v" onclick={() => toggle("colours")} aria-label="Edit colours">
        {#each colours.slice(0, 5) as colour, i (i)}
          <span class="sw" style:background={swatch(colour)}></span>
        {/each}
        +
      </button>
      {#if open === key("colours")}
        <div class="fx-menu menu">
          <div class="fx-mh">Colours in order</div>
          {#each colours as colour, i (i)}
            <div class="fx-row">
              <span class="sw" style:background={swatch(colour)}></span>
              <span class="fx-grow">
                {nameOf(colour) ?? `Colour ${i + 1}`}
              </span>
              <button
                type="button"
                class="fx-x"
                aria-label={`Remove colour ${i + 1}`}
                onclick={() => putColours(colours.filter((_, k) => k !== i))}
              >
                ✕
              </button>
            </div>
          {/each}
          <div class="fx-row">
            <input type="color" class="fx-field" bind:value={added} aria-label="New colour" />
            <button type="button" class="fx-sb" onclick={addColour}>+ Colour</button>
          </div>
          {#if names.length}
            <select
              class="fx-field"
              value=""
              aria-label="Add a palette colour"
              onchange={(e) => {
                const name = e.currentTarget.value;
                e.currentTarget.value = "";
                putColours([...colours, { Name: name }]);
              }}
            >
              <option value="">+ Palette colour</option>
              {#each names as colour (colour.name)}
                <option value={colour.name}>{colour.name}</option>
              {/each}
            </select>
          {/if}
        </div>
      {/if}
    </div>
  {/if}

  {#if step.kind === "Steps"}
    <div class="kv">
      Values
      <button type="button" class="v" onclick={() => toggle("values")} aria-label="Edit values">
        {values.map((v) => Math.round(v * 255)).join(" ") || "none"}
      </button>
      {#if open === key("values")}
        <div class="fx-menu menu">
          <div class="fx-mh">Values 0–255</div>
          {#each values as v, i (i)}
            <div class="fx-row">
              <input
                class="fx-field fx-grow"
                type="number"
                min="0"
                max="255"
                value={Math.round(v * 255)}
                aria-label={`Value ${i + 1}`}
                onchange={(e) =>
                  putValues(
                    values.map((old, k) =>
                      k === i ? Math.min(1, Math.max(0, Number(e.currentTarget.value) / 255)) : old,
                    ),
                  )}
              />
              <button
                type="button"
                class="fx-x"
                aria-label={`Remove value ${i + 1}`}
                onclick={() => putValues(values.filter((_, k) => k !== i))}
              >
                ✕
              </button>
            </div>
          {/each}
          <button type="button" class="fx-sb" onclick={() => putValues([...values, 0])}>
            + Value
          </button>
        </div>
      {/if}
    </div>
  {/if}

  {#each info.settings as spec (spec.name)}
    {const source = $derived(step.settings?.[spec.name])}
    <div
      class={["kv", { drop: droppable }]}
      role="group"
      aria-label={spec.label}
      ondragover={(e) => droppable && e.preventDefault()}
      ondrop={(e) => dropOn(e, spec.name)}
    >
      {spec.label}
      <!-- @req FR-805 -->
      <button
        type="button"
        class={["pk", { lane: source?.lane !== undefined, unset: source?.unset }]}
        aria-expanded={open === key(spec.name)}
        aria-label={`Source of ${spec.label}: ${text(spec)}`}
        onclick={() => toggle(spec.name)}
      >
        {text(spec)} ▾
      </button>
      {#if open === key(spec.name)}
        <div class="fx-menu menu">
          <div class="fx-mh">Channels here</div>
          {#each sourceOptions(definition, place, spec.name) as o (o.lane)}
            <button
              type="button"
              class={["fx-mi", { cur: o.current }]}
              onclick={() => change(setSource(definition, place, spec.name, o.lane))}
            >
              <span class="line" style:background={o.colour}></span>
              <span class="fx-grow">{o.lane}</span>
              <span class="type">{o.type}</span>
            </button>
          {/each}
          <!-- @req FR-980 -->
          {#each laneMenuBuiltins(definition) as which (which)}
            <button
              type="button"
              class="fx-mi"
              onclick={() => change(withBuiltinSource(definition, place, spec.name, which))}
            >
              <span class="fx-grow">{which}</span>
              <span class="type">adds the input</span>
            </button>
          {/each}
          <div class="fx-mh">Or</div>
          <button
            type="button"
            class={["fx-mi", { cur: source?.lane === undefined && !source?.unset }]}
            onclick={() => change(setSource(definition, place, spec.name, null))}
          >
            Value: {fixedText(step, spec)}
          </button>
          {#if spec.range === "Choice"}
            <select
              class="fx-field"
              aria-label={`${spec.label} value`}
              value={String(Math.round(fixedValue(step, spec)))}
              onchange={(e) =>
                change(
                  setFixed(
                    setSource(definition, place, spec.name, null),
                    place,
                    spec.name,
                    Number(e.currentTarget.value),
                  ),
                )}
            >
              {#each spec.choices ?? [] as name, i (name)}
                <option value={String(i)}>{name}</option>
              {/each}
            </select>
          {:else}
            {const percent = $derived(spec.range === "Number" && spec.low === 0 && spec.high === 1)}
            <input
              class="fx-field"
              type="number"
              aria-label={`${spec.label} value${percent ? " in percent" : ""}`}
              min={percent ? 0 : (spec.low ?? 0)}
              max={percent ? 100 : (spec.high ?? 1)}
              step={percent || spec.name === "levels" ? 1 : 0.05}
              value={percent ? Math.round(fixedValue(step, spec) * 100) : fixedValue(step, spec)}
              onchange={(e) => {
                const raw = Number(e.currentTarget.value) / (percent ? 100 : 1);
                const low = spec.low ?? 0;
                const high = spec.high ?? 1;
                change(
                  setFixed(
                    setSource(definition, place, spec.name, null),
                    place,
                    spec.name,
                    Math.min(high, Math.max(low, raw)),
                  ),
                );
              }}
            />
          {/if}
          <button
            type="button"
            class="fx-mi"
            onclick={() => change(promoteSetting(definition, place, spec.name))}
          >
            + New input “{spec.label}”
          </button>
        </div>
      {/if}
    </div>
  {/each}

  {#if step.kind === "Random"}
    <!-- @req FR-918 -->
    {#each step.writes as write, i (i)}
      <div class="kv">
        Writes
        <span class="write">
          <select
            class={["fx-field", { unset: write.lane === null }]}
            aria-label={`Lane ${i + 1} that step ${place + 1} writes`}
            value={write.new ? "+new" : (write.lane ?? "")}
            onchange={(e) => {
              const chosen = e.currentTarget.value;
              e.currentTarget.value = write.new ? "+new" : (write.lane ?? "");
              if (chosen) changeWrite(i, chooseWrite(definition, place, i, chosen));
            }}
          >
            {#if write.lane === null}
              <option value="">&lt;unset&gt;</option>
            {/if}
            <option value="+new">{write.new ? `+ ${write.lane}` : "+ new lane"}</option>
            {#each writeOptions(definition, place, i) as lane (lane)}
              <option value={lane}>{lane}</option>
            {/each}
          </select>
          {#if step.writes.length > 1}
            <button
              type="button"
              class="fx-x"
              aria-label={`Stop writing lane ${i + 1}`}
              onclick={() => changeWrite(i, removeWrite(definition, place, i))}
            >
              ✕
            </button>
          {/if}
        </span>
      </div>
    {/each}
    {#if step.writes.length < MAX_RANDOM_WRITES}
      <button type="button" class="fx-sb" onclick={() => change(addWrite(definition, place))}>
        + Lane
      </button>
    {/if}
  {/if}

  {#each step.kind === "Random" ? [] : step.writes as write, i (i)}
    {#if write.lane === null}
      <!-- @req FR-808 -->
      <label class="kv">
        Writes
        <select
          class="fx-field unset"
          value=""
          onchange={(e) => {
            const chosen = e.currentTarget.value;
            const taken = lanesAt(definition, count).map((l) => l.name);
            if (chosen) {
              save(
                setWrite(
                  definition,
                  place,
                  i,
                  chosen === "+new" ? freeName(taken, info.title) : chosen,
                  chosen === "+new",
                ),
              );
            }
          }}
        >
          <option value="">&lt;unset&gt;</option>
          <option value="+new">+ new lane</option>
          {#each lanesAt(definition, place) as lane (lane.name)}
            <option value={lane.name}>{lane.name}</option>
          {/each}
        </select>
      </label>
    {/if}
  {/each}

  {#if step.kind === "Script"}
    {#each step.writes as write, i (i)}
      <label class="formula">
        <span class="to">{write.new ? "+ " : ""}{write.lane ?? "unset"}</span>
        <textarea
          class={["mono", { bad: write.formula?.error }]}
          rows="2"
          maxlength="256"
          value={write.formula?.text ?? ""}
          onchange={(e) => putFormula(i, e.currentTarget.value)}></textarea>
        {#if write.formula?.error}
          <span class="error">{write.formula.error} The last valid formula keeps running.</span>
        {/if}
      </label>
    {/each}
    <button type="button" class="fx-sb" onclick={addFormula}>+ Lane</button>
  {/if}
{/snippet}

<style>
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
  .hdc.off > :not(.t) {
    opacity: var(--dim-muted);
  }
  .hdc.slim {
    padding: 0;
  }
  .strip {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: flex-start;
    gap: 6px;
    height: auto;
    padding: 10px 0;
    border: 0;
    background: none;
    color: var(--text);
    font-size: 12px;
  }
  .strip .pw {
    display: inline-flex;
    align-items: center;
    padding: 0 5px;
  }
  .strip .fx-wb {
    padding: 0 2px;
  }
  .name {
    writing-mode: vertical-rl;
    font-size: 13px;
    font-weight: 700;
    white-space: nowrap;
  }
  .t {
    display: flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    font-size: 14px;
    font-weight: 700;
    white-space: nowrap;
  }
  .title {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .grip {
    min-height: 22px;
    padding: 0 2px;
    border: 0;
    background: none;
    color: var(--faint);
    font-size: 12px;
    cursor: grab;
  }
  .pw {
    height: 22px;
    min-height: 22px;
    padding: 0 7px;
    border: 1px solid var(--ok-line);
    border-radius: 11px;
    background: var(--ok-bg);
    color: var(--ok);
    font-size: 10px;
    font-weight: 700;
  }
  .pw.off {
    border-color: var(--line-strong);
    background: var(--surface-2);
    color: var(--faint);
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
    border-radius: 6px;
  }
  .kv.drop {
    outline: 1px dashed var(--accent);
    background: var(--accent-soft);
  }
  .v,
  .pk,
  .curve {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 22px;
    min-height: 22px;
    max-width: 150px;
    padding: 0 7px;
    border: 1px solid var(--line-strong);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
  }
  .curve {
    height: 28px;
    min-height: 28px;
  }
  .pk.lane {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  .pk.unset {
    border-color: var(--warn);
    color: var(--warn-text);
  }
  .write {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .write select {
    width: 130px;
  }
  .menu {
    right: 0;
    top: 30px;
  }
  .line {
    width: 10px;
    height: 3px;
    border-radius: 2px;
  }
  .type {
    font-size: 10px;
    color: var(--faint);
  }
  .sw {
    width: 12px;
    height: 12px;
    border-radius: 3px;
  }
  .formula {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 12px;
  }
  .to {
    color: var(--ok);
    font-weight: 600;
  }
  textarea {
    box-sizing: border-box;
    width: 100%;
    resize: vertical;
    padding: 6px 8px;
    border: 1px solid var(--line-strong);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font-size: 12px;
  }
  textarea.bad {
    border-color: var(--warn);
  }
  .error {
    color: var(--warn-text);
    font-size: 11px;
  }
</style>
