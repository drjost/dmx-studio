<script lang="ts">
  // One instance in the list (FR-981): the input table, start and stop with
  // name, type and Direction, and the output matrix.
  import {
    DIRECTIONS,
    definitionOf,
    directionOf,
    inputRows,
    matrix,
    orderOf,
    errorsOf,
    showDirection,
    startsFolded,
    type LiveLevels,
  } from "../lib/effectscreen";
  import type { EffectDirection } from "../protocol/EffectDirection";
  import type { EffectInstance } from "../protocol/EffectInstance";
  import { FLASH_WARNING, unsetCount } from "../lib/effects";
  import type { ScreenContext } from "../screens/context";
  import MuteButton from "../components/MuteButton.svelte";
  import { effectMute } from "../lib/mute";
  import InstancePopup from "./InstancePopup.svelte";
  import type { Popup, RowDrag } from "./popup";

  let {
    ctx,
    instance,
    live,
    popup,
    setPopup,
    folds,
    setFolds,
    drag,
    setDrag,
    onDropTarget,
  }: {
    ctx: ScreenContext;
    instance: EffectInstance;
    live: LiveLevels;
    /** The open panel of this row. */
    popup: Popup | undefined;
    setPopup: (popup: Popup | undefined) => void;
    folds: Record<string, boolean>;
    setFolds: (folds: Record<string, boolean>) => void;
    drag: RowDrag;
    setDrag: (drag: RowDrag) => void;
    onDropTarget: () => void;
  } = $props();

  const show = $derived(ctx.show);
  const definition = $derived(definitionOf(show, instance));
  const running = $derived(show.running_effects?.includes(instance.name) ?? false);
  const flashing = $derived(show.flashing_effects?.includes(instance.name) ?? false);
  const warn = $derived(definition ? unsetCount(definition) : 0);
  const rows = $derived(inputRows(show, instance, live));
  const grid = $derived(matrix(show, instance, folds));
  const targets = $derived(instance.targets ?? []);
  const columns = $derived(
    `80px${grid.columns.length ? ` repeat(${grid.columns.length}, var(--col))` : ""}`,
  );
  const dot: Record<string, string> = {
    Red: "var(--attr-red)",
    Green: "var(--attr-green)",
    Blue: "var(--attr-blue)",
  };

  const same = (a: Popup | undefined, b: Popup) => JSON.stringify(a) === JSON.stringify(b);
  const toggle = (next: Popup) => setPopup(same(popup, next) ? undefined : next);
  const inputOpen = (name: string) => popup?.kind === "input" && popup.input === name;
  const cellOpen = (lane: string, column: string | undefined) =>
    popup?.kind === "cell" && popup.lane === lane && popup.column === column;

  function fold(group: string) {
    setPopup(undefined);
    setFolds({ ...folds, [group]: !(folds[group] ?? startsFolded(show, instance)) });
  }
  function column(index: number) {
    const found = grid.columns[index];
    if (!found) return;
    if (found.channel) toggle({ kind: "targets" });
    else if (found.no) toggle({ kind: "order", fixture: found.fixtures[0] });
    else toggle({ kind: "targets" });
  }

  // ---- drag a single fixture to another place (FR-965)
  const dragged = $derived(
    drag?.kind === "column" && drag.name === instance.name ? drag : undefined,
  );
  function dropColumn(fixture: number) {
    if (!dragged) return;
    ctx.send({
      type: "MoveEffectFixture",
      name: instance.name,
      fixture: dragged.fixture,
      to: orderOf(show, instance).indexOf(fixture),
    });
    setDrag(undefined);
  }
  let over = $state(false);
</script>

<!-- @req FR-981 -->
<article
  aria-label={instance.name}
  class={[
    "row",
    {
      open: popup,
      muted: instance.muted,
      over: over && drag?.kind === "target",
      droppable: drag?.kind === "target",
    },
  ]}
  ondragover={(e) => {
    if (drag?.kind !== "target") return;
    e.preventDefault();
    over = true;
  }}
  ondragleave={(e) => !e.currentTarget.contains(e.relatedTarget as Node | null) && (over = false)}
  ondrop={(e) => {
    e.preventDefault();
    over = false;
    onDropTarget();
  }}
>
  <!-- @req FR-982, FR-983 -->
  <div class="ins">
    {#each rows as r (r.name)}
      <button
        type="button"
        class={["input", { on: inputOpen(r.name) }]}
        aria-expanded={inputOpen(r.name)}
        aria-label={`Input ${r.name}: ${r.source}`}
        onclick={() => toggle({ kind: "input", input: r.name })}
      >
        <span class="source" title={r.source}>{r.source}</span>
        <span class="bar" aria-hidden="true">
          <span style:width={`${Math.round(r.share * 100)}%`}></span>
        </span>
        <span class="iname" title={r.name}>{r.name}</span>
      </button>
    {:else}
      <span class="noinput">No inputs</span>
    {/each}
  </div>

  <div class={["mid", { running }]}>
    <div class="head">
      <button
        type="button"
        class="run"
        aria-label={`${running ? "Stop" : "Start"} ${instance.name}`}
        aria-pressed={running}
        onclick={() =>
          ctx.send({ type: running ? "StopEffect" : "StartEffect", name: instance.name })}
      >
        <svg aria-hidden="true" width="12" height="12" viewBox="0 0 12 12" fill="currentColor">
          <path d={running ? "M2 2H10V10H2Z" : "M3 1L11 6L3 11Z"} />
        </svg>
      </button>
      <!-- @req FR-988 -->
      <button
        type="button"
        class="title"
        aria-expanded={popup?.kind === "menu"}
        title={`${instance.name}: rename and more`}
        onclick={() => toggle({ kind: "menu" })}
      >
        <span class="name">{instance.name}</span>
        <span class="type">{instance.definition}</span>
      </button>
      <!-- @req FR-1283, FR-1284 -->
      <MuteButton
        name={instance.name}
        muted={instance.muted ?? false}
        onclick={() => ctx.send(effectMute(instance.name, !instance.muted))}
      />
    </div>
    <!-- @req FR-972 -->
    {#if showDirection(show, instance)}
      <label class="direction">
        Direction
        <select
          value={directionOf(instance)}
          onchange={(e) =>
            ctx.send({
              type: "SetEffectDirection",
              name: instance.name,
              direction: e.currentTarget.value as EffectDirection,
            })}
        >
          {#each DIRECTIONS as d (d.value)}
            <option value={d.value}>{d.label}</option>
          {/each}
        </select>
      </label>
    {/if}
    <!-- @req FR-975 -->
    {#each [...new Set(errorsOf(show, instance).map((e) => e.message))] as message (message)}
      <span class="error" role="alert">{message}</span>
    {/each}
    {#if flashing}
      <span class="warn" role="alert" title={FLASH_WARNING}>⚠ Flashes fast: seizure risk</span>
    {/if}
    {#if warn}
      <span class="warn">⚠ {warn} unset in {instance.definition}</span>
    {/if}
  </div>

  <!-- @req FR-984, FR-985 -->
  <div class="outputs">
    <div class="scroll">
      <div class="mx" style:grid-template-columns={columns}>
        <button
          type="button"
          class="ln order"
          aria-expanded={popup?.kind === "order"}
          aria-label={`Order of ${instance.name}`}
          disabled={!targets.length}
          onclick={() => toggle({ kind: "order" })}
        >
          Order
        </button>
        {#each grid.heads as h, i (i)}
          <button
            type="button"
            class={["hd", "group", { channel: !h.group }]}
            style:grid-column={`span ${h.span}`}
            aria-expanded={h.group ? h.open : undefined}
            title={h.group
              ? `${h.open ? "Fold" : "Unfold"} ${h.name.slice(2)}`
              : h.name === "Group ch."
                ? "Group channel"
                : h.name}
            onclick={() => (h.group ? fold(h.group) : toggle({ kind: "targets" }))}
          >
            {h.name}
          </button>
        {/each}
      </div>
      {#if grid.columns.length}
        <div class="mx" style:grid-template-columns={columns}>
          <span class="ln"></span>
          {#each grid.columns as c, i (c.key)}
            <button
              type="button"
              class={[
                "hd",
                {
                  movable: c.movable,
                  dragging: dragged !== undefined && dragged.fixture === c.fixtures[0],
                },
              ]}
              title={c.also.length ? `${c.title}. Also in ${c.also.join(", ")}` : c.title}
              draggable={c.movable}
              ondragstart={(e) => {
                e.dataTransfer?.setData("text/plain", c.name);
                setDrag({ kind: "column", name: instance.name, fixture: c.fixtures[0] ?? 0 });
              }}
              ondragend={() => setDrag(undefined)}
              ondragover={(e) => dragged && e.preventDefault()}
              ondrop={(e) => {
                if (!dragged || c.fixtures[0] === undefined) return;
                e.preventDefault();
                e.stopPropagation();
                dropColumn(c.fixtures[0]);
              }}
              onclick={() => column(i)}
            >
              {#if c.no}<span class="no">{c.no}</span>{/if}
              {#if c.name}<span class="fname">{c.name}</span>{/if}
              {#if c.also.length}<span class="also" aria-hidden="true">*</span>{/if}
            </button>
          {/each}
        </div>
      {/if}
      {#each grid.lanes as l (l.name)}
        <div class="mx" style:grid-template-columns={columns}>
          <button
            type="button"
            class="ln"
            aria-label={`Channels of ${l.name} for all targets`}
            aria-expanded={cellOpen(l.name, undefined)}
            disabled={!targets.length}
            title={l.name}
            onclick={() => toggle({ kind: "cell", lane: l.name })}
          >
            {#if dot[l.name]}<span class="dot" style:background={dot[l.name]}></span>{/if}
            <span class="lname">{l.name}</span>
          </button>
          {#each l.cells as cell, i (grid.columns[i]?.key)}
            {const col = $derived(grid.columns[i])}
            <button
              type="button"
              class={[
                "c",
                {
                  own: cell.hand,
                  bad: cell.missing,
                  err: cell.error,
                  off: cell.text === "off",
                  sel: cellOpen(l.name, col?.key),
                },
              ]}
              aria-expanded={cellOpen(l.name, col?.key)}
              aria-label={`${l.name} on ${col?.title.split(":")[0]}: ${cell.text === "?" ? "no channel, choose one" : cell.text}${cell.hand ? ", set by hand" : ""}`}
              title={cell.error
                ? "A phased lane cannot drive a group channel"
                : cell.missing
                  ? `No channel ${l.name}`
                  : cell.text}
              onclick={() => toggle({ kind: "cell", lane: l.name, column: col?.key })}
            >
              {cell.text}
            </button>
          {/each}
        </div>
      {/each}
    </div>
    <button
      type="button"
      class={["add", { empty: !targets.length }]}
      aria-label={`Choose targets of ${instance.name}`}
      aria-expanded={popup?.kind === "targets"}
      onclick={() => toggle({ kind: "targets" })}
    >
      {targets.length ? "+" : "+ Group or fixtures"}
    </button>
  </div>
  <!-- @req FR-996 -->
  {#if grid.notes.length}
    <p class="note">* {grid.notes.join(" ")}</p>
  {/if}

  {#if popup}
    <InstancePopup {ctx} {instance} {popup} {setPopup} {live} {grid} />
  {/if}
</article>

<style>
  .row {
    position: relative;
    display: grid;
    grid-template-columns: var(--ins) var(--mid) minmax(0, 1fr);
    gap: 4px 14px;
    align-items: stretch;
    padding: 8px 16px;
    border-bottom: 1px solid var(--line-soft);
  }
  /* @req FR-1284 */
  .row.muted .ins,
  .row.muted .outputs,
  .row.muted .title {
    opacity: 0.5;
  }
  .row.open {
    background: var(--surface-2);
  }
  .row.droppable {
    outline: 1px dashed var(--accent-line);
    outline-offset: -3px;
  }
  .row.over {
    outline: 2px dashed var(--accent);
    background: var(--accent-bg);
  }
  /* The compact controls of the list; touch keeps its 44 px areas (app.css). */
  button {
    min-height: 0;
  }
  .ins {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .input {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 36px 64px;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 28px;
    padding: 0 8px;
    border: 1px solid var(--line);
    border-radius: 4px;
    background: var(--bg);
    font-size: 12px;
    text-align: left;
  }
  .input:hover {
    background: var(--line);
  }
  .input.on {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  .source {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--label);
  }
  .bar {
    height: 4px;
    border-radius: 2px;
    background: var(--line);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 4px;
    background: var(--accent);
  }
  .iname {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
    text-align: right;
  }
  .noinput {
    padding: 4px 8px;
    color: var(--faint);
    font-size: 12px;
  }
  .mid {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding: 4px 6px;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--surface-2);
  }
  .mid.running {
    border-color: var(--ok-line);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .run {
    flex: none;
    width: 34px;
    height: 34px;
    padding: 0;
    border: 1px solid var(--line-strong);
    border-radius: 17px;
    background: var(--bg);
  }
  .running .run {
    border-color: var(--ok-line);
    background: var(--ok-bg);
    color: var(--ok);
  }
  .title {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: center;
    gap: 1px;
    min-height: 34px;
    padding: 0 4px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    text-align: left;
  }
  .title:hover {
    background: var(--line);
  }
  .name,
  .type {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name {
    font-size: 14px;
    font-weight: 600;
  }
  .type {
    font-size: 12px;
    color: var(--muted);
  }
  .direction {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--muted);
  }
  .direction select {
    flex: 1;
    min-width: 0;
    height: 28px;
    padding: 0 6px;
    border-radius: 6px;
    font-size: 12px;
    color: var(--text);
  }
  .error {
    margin: 0;
    padding: 0;
    border: 0;
    background: none;
    font-size: 12px;
    line-height: 1.35;
    color: var(--danger);
  }
  .warn {
    font-size: 12px;
    color: var(--warn-text);
  }
  .outputs {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    min-width: 0;
  }
  .scroll {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    overflow-x: auto;
  }
  .mx {
    display: grid;
    align-items: stretch;
    gap: 2px;
    width: max-content;
  }
  .hd {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    min-width: 0;
    min-height: 24px;
    padding: 0 4px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
  }
  .hd:hover {
    background: var(--line);
  }
  .hd.group {
    background: var(--accent-bg);
    color: var(--accent-bright);
    font-weight: 600;
  }
  .hd.group.channel {
    background: var(--surface-3);
  }
  .hd.movable {
    cursor: grab;
  }
  .hd.dragging {
    background: var(--accent-bg);
    outline: 1px dashed var(--accent);
  }
  .no {
    font-weight: 700;
    color: var(--accent-text);
  }
  .fname {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .also {
    color: var(--muted);
  }
  .ln {
    position: sticky;
    left: 0;
    z-index: 2;
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 5px;
    min-width: 0;
    min-height: 26px;
    padding: 0 6px;
    border: 0;
    border-radius: 4px;
    background: var(--surface);
    font-size: 12px;
    font-weight: 600;
    text-align: left;
  }
  .row.open .ln {
    background: var(--surface-2);
  }
  button.ln:hover:not(:disabled) {
    background: var(--line);
  }
  .ln.order {
    font-weight: 500;
    color: var(--accent-text);
  }
  .lname {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 4px;
  }
  .c {
    display: block;
    min-width: 0;
    min-height: 26px;
    padding: 0 4px;
    border: 1px solid var(--line);
    border-radius: 4px;
    background: var(--bg);
    color: var(--label);
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .c:hover {
    background: var(--line);
  }
  .c.off {
    color: var(--faint);
  }
  .c.own {
    border-color: var(--accent);
    color: var(--accent-bright);
  }
  .c.bad {
    border: 1px dashed var(--warn);
    color: var(--warn-text);
  }
  .c.err {
    border: 1px solid var(--danger-line);
    background: var(--danger-bg);
    color: var(--danger);
    font-weight: 600;
  }
  .c.sel {
    background: var(--accent-bg);
    border-color: var(--accent);
    color: var(--white);
  }
  .add {
    flex: none;
    min-width: 30px;
    min-height: 26px;
    padding: 0 9px;
    border: 1px dashed var(--line-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--muted);
    font-size: 12px;
    font-weight: 600;
  }
  .add.empty {
    border-color: var(--warn);
    color: var(--warn-text);
  }
  .note {
    grid-column: 3;
    margin: 0;
    font-size: 11px;
    color: var(--muted);
  }
</style>
