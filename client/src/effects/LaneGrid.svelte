<script lang="ts">
  // The lanes area (Editor.dc.html): one row per lane under the columns of
  // the definition, with ports where a step reads or writes it, the test
  // sliders at the inputs and Publish at the output column.
  import {
    laneColour,
    laneGrid,
    lineEnds,
    moveDropLanes,
    publishLane,
    range,
    renameLane,
    renameOutput,
    rowSize,
    setSource,
    typeText,
    unpublish,
    valueText,
    usesOf,
    type LaneRow,
  } from "../lib/effects";
  import type { EffectDefinition } from "../protocol/EffectDefinition";
  import type { EffectPreviewReport } from "../protocol/EffectPreviewReport";
  import type { Drag } from "./drag";

  let {
    definition,
    folded,
    columns,
    report,
    values,
    setValue,
    learn,
    learning,
    learned,
    open,
    setOpen,
    drag,
    setDrag,
    save,
    refuse,
    remove,
  }: {
    definition: EffectDefinition;
    /** The ids of the steps shown as narrow columns (FR-1002). */
    folded: number[];
    /** The grid template of the step headers. */
    columns: string;
    report: EffectPreviewReport | undefined;
    /** The values of the test sliders. */
    values: Record<string, number>;
    setValue: (input: string, value: number) => void;
    /** Links the next moved MIDI control to the slider of an input. */
    learn: (input: string) => void;
    /** The input that waits for a control, and those that have one. */
    learning: string | null;
    learned: string[];
    open: string;
    setOpen: (key: string) => void;
    drag: Drag;
    setDrag: (drag: Drag) => void;
    save: (next: EffectDefinition) => void;
    refuse: (message: string) => void;
    /** Removes a lane, after asking where it is used. */
    remove: (lane: string) => void;
  } = $props();

  const rows = $derived(laneGrid(definition));
  const steps = $derived(definition.steps ?? []);
  const last = $derived(steps.length + 1);
  // The publish name that was refused, by lane.
  let refused = $state("");

  function typeLine(row: LaneRow): string {
    if (row.builtin) return `${typeText(row.kind).split(" ")[0]} · built in`;
    return row.input ? `${typeText(row.kind)} · test` : typeText(row.kind);
  }

  function live(row: LaneRow, column: number): string {
    const step = steps[column - 1];
    const write = report?.writes.find((w) => w.step === step?.id && w.lane === row.lane);
    return write ? `F1 ${valueText(row.kind, write.value)}` : "";
  }

  /** The value of an input for the first test fixture (FR-999). */
  function inputLive(row: LaneRow): string {
    const value = report?.values[0]?.[report.lanes.indexOf(row.lane)];
    return value === undefined ? "" : `F1 ${valueText(row.kind, value)}`;
  }

  // @req FR-807
  function startPort(event: DragEvent, data: Exclude<Drag, undefined>) {
    event.dataTransfer?.setData("text/plain", "port");
    setOpen("");
    setDrag(data);
  }
  function takes(row: LaneRow, column: number): boolean {
    if (!drag || !("step" in drag) || drag.step !== column - 1) return false;
    return moveDropLanes(definition, drag.step, drag.setting).includes(row.lane);
  }
  function drop(event: DragEvent, row: LaneRow, column: number) {
    if (!drag || !("step" in drag) || !takes(row, column)) return;
    event.preventDefault();
    save(setSource(definition, drag.step, drag.setting, row.lane));
    setDrag(undefined);
  }

  // @req FR-809
  function publish(lane: string, name: string, renaming: boolean, field?: HTMLInputElement) {
    const result = (renaming ? renameOutput : publishLane)(definition, lane, name);
    if ("error" in result) {
      refuse(result.error);
      refused = lane;
      if (field) field.value = definition.outputs.find((o) => o.lane === lane)?.name ?? "";
    } else {
      refused = "";
      save(result.value);
    }
  }

  function rename(lane: string, name: string) {
    const result = renameLane(definition, lane, name);
    if ("error" in result) refuse(result.error);
    else {
      setOpen("");
      save(result.value);
    }
  }

  const column = (i: number) =>
    i === 0 ? "var(--accent-line)" : i === last ? "var(--accent-bright)" : "var(--line-strong)";
</script>

<!-- @req FR-800, FR-807, FR-809, FR-999 -->
<div class="lanes" role="group" aria-label="Lanes">
  {#each rows as row, r (row.lane)}
    {const colour = $derived(laneColour(row.kind))}
    {const size = $derived(rowSize(row))}
    {const fold = $derived(size === "fold")}
    <div class={["row", size]} style:grid-template-columns={columns}>
      {#each row.cells as cell, i (i)}
        {const thick = $derived(row.spreadFrom !== null && i >= row.spreadFrom)}
        <!-- A folded step shows the lines and ports only (FR-1002). -->
        {const slim = $derived(i > 0 && i < last && folded.includes(steps[i - 1]?.id ?? -1))}
        <div
          class={["cl", { fold, last: r === rows.length - 1 }]}
          style:border-color={column(i)}
          style:opacity={i > 0 && i < last && steps[i - 1]?.bypass ? 0.4 : 1}
          role="group"
          aria-label={`${row.lane}, ${i === 0 ? "input" : i === last ? "output" : `step ${i}`}`}
          ondragover={(e) => takes(row, i) && e.preventDefault()}
          ondrop={(e) => drop(e, row, i)}
        >
          {#if fold}
            {#if lineEnds(cell.kind).left}
              <div class="line left faint" style:background={colour}></div>
            {/if}
            {#if lineEnds(cell.kind).right}
              <div class="line right faint" style:background={colour}></div>
            {/if}
            {#if i === 0}
              <div class="folded" title={`${row.lane} · nothing uses it, folded`}>
                <span>{row.lane}</span>
                <span class="why">· nothing uses it, folded</span>
                {#if row.input}
                  <button
                    type="button"
                    class="fx-x small"
                    aria-label={`Remove ${row.lane}`}
                    onclick={() => remove(row.lane)}
                  >
                    ✕
                  </button>
                {/if}
              </div>
            {/if}
          {:else}
            {#if lineEnds(cell.kind).left}
              <div class={["line", "left", { thick }]} style:background={colour}></div>
            {/if}
            {#if lineEnds(cell.kind).right}
              <div class={["line", "right", { thick }]} style:background={colour}></div>
            {/if}
            {#if cell.kind === "read" || cell.kind === "mod" || cell.kind === "out"}
              <div class="pt in" style:border-color={colour}></div>
            {/if}
            {#if lineEnds(cell.kind).right && cell.kind !== "pass" && cell.kind !== "read"}
              <!-- The port of the lane: drag it onto a setting. -->
              <div
                class="pt out"
                style:background={colour}
                draggable="true"
                role="button"
                tabindex="-1"
                aria-label={`Port of ${row.lane}`}
                title="Drag onto a setting of a step"
                ondragstart={(e) => startPort(e, { lane: row.lane })}
                ondragend={() => setDrag(undefined)}
              ></div>
            {/if}

            {#if slim}
              <!-- Nothing but the line and the ports. -->
            {:else if cell.kind === "in"}
              <div class={["input", { noslider: row.builtin }]}>
                <span class="who">
                  <b>{row.lane}<em>{inputLive(row)}</em></b>
                  <span>{typeLine(row)}</span>
                </span>
                {#if !row.builtin}
                  {const limits = $derived(range(row.kind))}
                  <input
                    class="fx-range"
                    type="range"
                    min={limits[0]}
                    max={limits[1]}
                    step={row.kind.type === "Number" || row.kind.type === "Time" ? 0.01 : 1}
                    value={values[row.lane] ??
                      definition.inputs.find((x) => x.name === row.lane)?.default}
                    aria-label={`Test value for ${row.lane}`}
                    oninput={(e) => setValue(row.lane, Number(e.currentTarget.value))}
                  />
                  <!-- @req FR-825 -->
                  <button
                    type="button"
                    class={["fx-x", "midi", { on: learned.includes(row.lane) }]}
                    aria-label={`MIDI learn for ${row.lane}`}
                    aria-pressed={learning === row.lane}
                    title={learning === row.lane
                      ? "Move a fader, knob or button on the MIDI controller"
                      : learned.includes(row.lane)
                        ? "Linked for this session; press to learn again"
                        : "MIDI learn"}
                    onclick={() => learn(row.lane)}
                  >
                    {learning === row.lane ? "move…" : "MIDI"}
                  </button>
                {/if}
                <button
                  type="button"
                  class="fx-x"
                  aria-label={`Remove ${row.lane}`}
                  onclick={() => remove(row.lane)}
                >
                  ✕
                </button>
              </div>
            {:else if cell.kind === "read"}
              <div class="chips">
                {#each cell.ports as port (port.setting)}
                  <span
                    class="dg"
                    style:color={colour}
                    style:border-color={colour}
                    draggable="true"
                    role="button"
                    tabindex="-1"
                    title="Drag to another lane to change the channel"
                    ondragstart={(e) => startPort(e, { step: port.step, setting: port.setting })}
                    ondragend={() => setDrag(undefined)}
                  >
                    → {port.label}
                  </span>
                {/each}
                {#if cell.formula}
                  <span class="dg" style:color={colour} style:border-color={colour}>
                    → formula
                  </span>
                {/if}
              </div>
            {:else if cell.kind === "new" || cell.kind === "mod"}
              {const menu = $derived(`lane:${row.lane}:${i}`)}
              <button
                type="button"
                class={["cp", cell.kind]}
                aria-expanded={open === menu}
                onclick={() => setOpen(open === menu ? "" : menu)}
              >
                {cell.kind === "new"
                  ? `+ ${row.lane} · ${typeText(row.kind)}`
                  : `changes ${row.lane}`}
                {#each cell.ports as port (port.setting)}
                  · {port.label}
                {/each}
              </button>
              {#if open === menu}
                <div class="fx-menu menu">
                  <div class="fx-mh">Lane {row.lane}</div>
                  <input
                    class="fx-field"
                    value={row.lane}
                    aria-label="Lane name"
                    onchange={(e) => rename(row.lane, e.currentTarget.value)}
                  />
                  <button type="button" class="fx-mi" onclick={() => remove(row.lane)}>
                    Remove lane{usesOf(definition, row.lane).length ? "…" : ""}
                  </button>
                </div>
              {/if}
              {#if live(row, i)}
                <div class="val">
                  {#if ["red", "green", "blue"].includes(row.lane.toLowerCase())}
                    <span class="sw" style:background={row.lane.toLowerCase()}></span>
                  {/if}
                  {live(row, i)}
                </div>
              {/if}
            {:else if cell.kind === "out"}
              {#if cell.output !== undefined}
                <div class="pub">
                  <input
                    type="text"
                    value={cell.output}
                    class={{ bad: refused === row.lane }}
                    aria-label={`Published name of ${row.lane}`}
                    onchange={(e) =>
                      publish(row.lane, e.currentTarget.value, true, e.currentTarget)}
                  />
                  <button
                    type="button"
                    class="fx-x"
                    aria-label={`Stop publishing ${row.lane}`}
                    onclick={() => save(unpublish(definition, row.lane))}
                  >
                    ✕
                  </button>
                </div>
                {#if refused === row.lane}<div class="dup">name used twice</div>{/if}
              {:else}
                <button
                  type="button"
                  class="publish"
                  onclick={() => publish(row.lane, row.lane, false)}
                >
                  Publish
                </button>
                {#if refused === row.lane}<div class="dup">name used twice</div>{/if}
              {/if}
            {:else if cell.kind === "end"}
              <div class="builtin">built in</div>
            {/if}
            {#if takes(row, i)}
              <div class="dropok"></div>
            {/if}
          {/if}
        </div>
      {/each}
    </div>
  {/each}
</div>

<style>
  .row {
    display: grid;
    column-gap: 12px;
  }
  .cl {
    position: relative;
    box-sizing: border-box;
    height: 50px;
    border-left: 1px solid;
    border-right: 1px solid;
    background: var(--surface-2);
  }
  .cl.fold {
    height: 20px;
  }
  .cl.last {
    border-bottom: 1px solid;
    border-radius: 0 0 10px 10px;
  }
  .line {
    position: absolute;
    top: 50%;
    height: 2px;
    margin-top: -1px;
  }
  .line.thick {
    height: 4px;
    margin-top: -2px;
  }
  .line.left {
    left: -13px;
    right: 50%;
  }
  .line.right {
    left: 50%;
    right: 0;
  }
  .line.faint {
    opacity: 0.35;
  }
  .pt {
    position: absolute;
    top: calc(50% - 6px);
    z-index: 2;
    box-sizing: border-box;
    width: 12px;
    height: 12px;
    border-radius: 6px;
  }
  .pt.in {
    left: -7px;
    border: 2px solid;
    background: var(--bg);
  }
  .pt.out {
    right: -7px;
    z-index: 3;
    cursor: grab;
  }
  /* Two rows, so that the type keeps its full text: the name with the
     buttons, then the type with the test slider. */
  .input {
    position: absolute;
    inset: 6px 16px 6px 10px;
    z-index: 1;
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto auto;
    grid-template-rows: auto auto;
    align-content: center;
    align-items: center;
    column-gap: 6px;
    background: var(--surface-2);
  }
  .who {
    display: contents;
    line-height: 15px;
    white-space: nowrap;
  }
  .who b {
    grid-area: 1 / 1 / 2 / 3;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: 13px;
  }
  .who span {
    grid-area: 2 / 1;
    font-size: var(--fs-small);
    color: var(--faint);
  }
  .who em {
    margin-left: 6px;
    font: 500 10px var(--mono);
    font-style: normal;
    color: var(--faint);
  }
  /* Within the input column: a long name is cut, not spread over the steps. */
  .folded {
    position: absolute;
    right: 4px;
    left: 10px;
    top: 1px;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 6px;
    padding-right: 6px;
    background: var(--surface-2);
    color: var(--faint);
    font-size: var(--fs-small);
    white-space: nowrap;
  }
  .folded span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* The explanation gives way before the name of the lane does. */
  .folded .why {
    flex-shrink: 100;
  }
  .fx-x.small {
    width: 14px;
    height: 14px;
    min-height: 14px;
    font-size: 8px;
  }
  .chips {
    position: absolute;
    left: 14px;
    top: calc(50% - 18px);
    z-index: 3;
    display: flex;
    gap: 4px;
  }
  .dg {
    display: inline-flex;
    align-items: center;
    height: 22px;
    padding: 0 7px;
    border: 1px solid;
    border-radius: 6px;
    background: var(--bg);
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
    cursor: grab;
  }
  .cp {
    position: absolute;
    top: calc(50% - 18px);
    z-index: 2;
    justify-content: flex-start;
    height: 22px;
    min-height: 22px;
    padding: 0 7px;
    border: 1px solid var(--ok-line);
    border-radius: 6px;
    background: var(--ok-bg);
    color: var(--ok);
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
  }
  .cp.new {
    left: auto;
    right: 14px;
    max-width: calc(100% - 20px);
  }
  .cp.mod {
    left: 14px;
    right: 14px;
  }
  .menu {
    left: 14px;
    top: 32px;
  }
  .val {
    position: absolute;
    right: 14px;
    bottom: 4px;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 4px;
    font: 500 10px var(--mono);
    color: var(--faint);
  }
  .sw {
    width: 10px;
    height: 10px;
    border-radius: 2px;
  }
  .pub {
    position: absolute;
    left: 16px;
    right: 12px;
    top: calc(50% - 12px);
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .pub input[type="text"] {
    flex: 1;
    min-width: 0;
    box-sizing: border-box;
    height: 24px;
    padding: 0 6px;
    border: 1px solid var(--warn);
    border-radius: 6px;
    background: var(--warn-bg);
    color: var(--warn-text);
    box-shadow: none;
    font-size: 12px;
    font-weight: 600;
  }
  .pub input.bad {
    border-color: var(--danger);
  }
  .dup {
    position: absolute;
    left: 16px;
    bottom: 1px;
    z-index: 3;
    color: var(--danger);
    font-size: var(--fs-small);
  }
  .publish {
    position: absolute;
    left: 16px;
    top: calc(50% - 12px);
    z-index: 3;
    height: 24px;
    min-height: 24px;
    padding: 0 8px;
    border: 1px dashed var(--line-strong);
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--muted);
    font-size: var(--fs-small);
    font-weight: 600;
  }
  .builtin {
    position: absolute;
    left: 16px;
    top: calc(50% - 9px);
    z-index: 3;
    padding: 0 4px;
    background: var(--surface-2);
    color: var(--faint);
    font-size: 12px;
    font-weight: 600;
  }
  .dropok {
    position: absolute;
    inset: 3px;
    z-index: 4;
    border: 1px dashed var(--accent);
    border-radius: 6px;
    background: var(--accent-soft);
    pointer-events: none;
  }
  .midi {
    width: auto;
    padding: 0 2px;
    font-size: var(--fs-small);
    color: var(--faint);
  }
  .midi.on {
    color: var(--ok);
  }
  .midi[aria-pressed="true"] {
    color: var(--accent-text);
  }
  .input > .midi {
    grid-area: 1 / 3;
  }
  .input > .fx-x:last-child {
    grid-area: 1 / 4;
  }
  .input.noslider > .fx-x {
    grid-area: 1 / 4 / 3 / 5;
  }
  /* What the type leaves of the second row. */
  .input input[type="range"].fx-range {
    grid-area: 2 / 2 / 3 / 5;
    width: 100%;
    min-width: 0;
    height: 16px;
    margin: 0;
  }
  /* By touch a slider is 44 px high: its row is higher, so that it does not
     lie over the lane above and below. */
  @media (pointer: coarse) {
    .row.slider .cl {
      height: 76px;
    }
  }
</style>
