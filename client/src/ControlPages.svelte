<script lang="ts">
  // Control pages on the fixed 8 × 6 grid (ADR-0064), reflowed to 4 columns
  // on the phone (FR-504). Edit mode starts only by holding the lock
  // (FR-545); then a drawer offers control kinds and project items to drag
  // onto the page (FR-388), and controls move and resize by dragging.
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { Control } from "./protocol/Control";
  import type { Layout } from "./protocol/Layout";
  import type { State } from "./protocol/State";
  import { chooseLayout, chosenLayout, editMessage, pageTabs, phoneGrid } from "./lib/controlpages";
  import {
    COLUMNS,
    DRAWER_TABS,
    ROWS,
    addPage,
    canDeletePage,
    colourOf,
    deleteNeedsConfirmation,
    deletePage,
    dismissLeftOut,
    drawerItems,
    dropItem,
    duplicatePage,
    freeCells,
    kindInfo,
    labelOf,
    leftOutText,
    moveControlTo,
    movePage,
    newLayout,
    renamePage,
    resizeControlBy,
    type DrawerItem,
    type DrawerTab,
    type Edit,
  } from "./lib/pages";
  import ControlProperties from "./components/ControlProperties.svelte";
  import LiveControl from "./components/LiveControl.svelte";

  let {
    show,
    selection,
    send,
    phone = false,
  }: {
    show: State;
    selection: number[];
    send: (message: ClientMessage) => void;
    /** The phone layout: controls in 4 columns in page order (FR-504). */
    phone?: boolean;
  } = $props();

  const HOLD_MS = 600;

  // Which layout this device shows (FR-042); bumped when the choice changes.
  let choice = $state(0);
  const layout: Layout | undefined = $derived.by(() => {
    void choice;
    return chosenLayout(localStorage, show.layouts);
  });

  let page = $state(0);
  let editing = $state(false);
  let selected: number | undefined = $state();
  let error = $state("");
  let tab: DrawerTab = $state("Controls");
  // A drawer item chosen by a tap; the next tap on a cell drops it there.
  let armed: DrawerItem | undefined = $state();
  let confirmDelete = $state(false);

  const current = $derived(layout ? Math.min(page, Math.max(layout.pages.length - 1, 0)) : 0);
  const shownPage = $derived(layout?.pages[current]);
  // @req FR-504: on the phone, controls in 4 columns in page order while not editing.
  const compact = $derived(phone && !editing);
  const placed = $derived(
    shownPage ? (compact ? phoneGrid(shownPage.controls) : shownPage.controls) : [],
  );
  const rows = $derived(compact ? Math.max(2, ...placed.map((c) => c.y + c.h - 1)) : ROWS);
  const leftOut = $derived(leftOutText(shownPage));

  function choose(name: string) {
    chooseLayout(localStorage, name);
    choice += 1;
    page = 0;
    selected = undefined;
  }

  function uniqueName(base: string, taken: string[]): string {
    if (!taken.includes(base)) return base;
    let n = 2;
    while (taken.includes(`${base} ${n}`)) n += 1;
    return `${base} ${n}`;
  }

  function createLayout() {
    const name = uniqueName(
      phone ? "Phone" : "Desk",
      show.layouts.map((l) => l.name),
    );
    send({ type: "SetLayout", layout: newLayout(name) });
    choose(name);
    editing = true;
  }

  // Every edit is saved at once for every device, only in edit mode (FR-041).
  function apply(edit: Edit) {
    error = edit.error ?? "";
    const message = editMessage(editing, { layout: edit.layout, error: edit.error });
    if (!message) return;
    send(message);
    if (edit.page !== undefined) page = edit.page;
    selected = edit.selected;
  }

  // @req FR-545: edit mode starts only by holding the lock.
  let holdTimer: ReturnType<typeof setTimeout> | undefined;
  function holdStart() {
    holdTimer = setTimeout(() => {
      editing = true;
      holdTimer = undefined;
    }, HOLD_MS);
  }
  function holdEnd() {
    if (holdTimer) clearTimeout(holdTimer);
    holdTimer = undefined;
  }
  function stopEditing() {
    editing = false;
    selected = undefined;
    armed = undefined;
    confirmDelete = false;
    error = "";
  }

  // @req FR-387
  function askDelete() {
    if (!layout) return;
    if (deleteNeedsConfirmation(layout, current)) confirmDelete = true;
    else apply(deletePage(layout, current));
  }

  // ---- Dragging (FR-390 to FR-395) ----
  let grid: HTMLDivElement | undefined = $state();
  type Drag =
    | { type: "item"; item: DrawerItem; name: string }
    | { type: "move"; index: number; dx: number; dy: number }
    | { type: "resize"; index: number };
  let drag: Drag | undefined = $state();
  let ghost: { x: number; y: number } | undefined = $state();
  let hover: { x: number; y: number } | undefined = $state();
  let startAt = { x: 0, y: 0 };
  let dragged = false;

  /** The cell under a point of the grid, or undefined outside it. */
  function cellAt(clientX: number, clientY: number): { x: number; y: number } | undefined {
    if (!grid) return undefined;
    const box = grid.getBoundingClientRect();
    if (clientX < box.left || clientX > box.right || clientY < box.top || clientY > box.bottom) {
      return undefined;
    }
    const x = Math.min(COLUMNS, Math.floor(((clientX - box.left) / box.width) * COLUMNS) + 1);
    const y = Math.min(ROWS, Math.floor(((clientY - box.top) / box.height) * ROWS) + 1);
    return { x, y };
  }

  function begin(event: PointerEvent, next: Drag) {
    if (event.button !== 0) return;
    drag = next;
    dragged = false;
    startAt = { x: event.clientX, y: event.clientY };
    ghost = undefined;
    window.addEventListener("pointermove", follow);
    window.addEventListener("pointerup", finish, { once: true });
    window.addEventListener("pointercancel", cancelDrag, { once: true });
  }

  function follow(event: PointerEvent) {
    if (!drag) return;
    if (!dragged && Math.hypot(event.clientX - startAt.x, event.clientY - startAt.y) < 6) return;
    dragged = true;
    ghost = { x: event.clientX, y: event.clientY };
    hover = cellAt(event.clientX, event.clientY);
  }

  function cancelDrag() {
    window.removeEventListener("pointermove", follow);
    window.removeEventListener("pointerup", finish);
    drag = undefined;
    ghost = undefined;
    hover = undefined;
  }

  function finish(event: PointerEvent) {
    const d = drag;
    const moved = dragged;
    cancelDrag();
    if (!d || !layout) return;
    if (!moved) {
      // A tap: arm a drawer item, or select a control.
      if (d.type === "item") armed = armed === d.item ? undefined : d.item;
      else selected = d.index;
      return;
    }
    const cell = cellAt(event.clientX, event.clientY);
    if (!cell) return;
    if (d.type === "item") apply(dropItem(layout, current, cell.x, cell.y, d.item));
    else if (d.type === "move") {
      apply(moveControlTo(layout, current, d.index, cell.x - d.dx, cell.y - d.dy));
    } else {
      const control = layout.pages[current]!.controls[d.index]!;
      const w = Math.max(1, cell.x - control.x + 1);
      const h = Math.max(1, cell.y - control.y + 1);
      apply(resizeControlBy(layout, current, d.index, w - control.w, h - control.h));
    }
  }

  function grabControl(event: PointerEvent, index: number, control: Control) {
    const cell = cellAt(event.clientX, event.clientY);
    begin(event, {
      type: "move",
      index,
      dx: cell ? cell.x - control.x : 0,
      dy: cell ? cell.y - control.y : 0,
    });
  }

  // @req FR-390, FR-391, FR-392: a tap on a cell or control drops the armed item.
  function dropArmed(x: number, y: number): boolean {
    if (!layout || !armed) return false;
    apply(dropItem(layout, current, x, y, armed));
    armed = undefined;
    return true;
  }

  function keyControl(event: KeyboardEvent, index: number, control: Control) {
    if (!layout) return;
    const step: Record<string, [number, number]> = {
      ArrowLeft: [-1, 0],
      ArrowRight: [1, 0],
      ArrowUp: [0, -1],
      ArrowDown: [0, 1],
    };
    const d = step[event.key];
    if (!d) return;
    event.preventDefault();
    apply(
      event.shiftKey
        ? resizeControlBy(layout, current, index, d[0], d[1])
        : moveControlTo(layout, current, index, control.x + d[0], control.y + d[1]),
    );
  }

  function armKey(event: KeyboardEvent, item: DrawerItem) {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      armed = armed === item ? undefined : item;
    }
  }
</script>

{#if show.layouts.length === 0}
  <section class="empty">
    <h2>Control pages</h2>
    <p>
      No layout yet. A layout holds pages of buttons, faders and pickers on a grid of 8 × 6 cells.
    </p>
    <button type="button" class="primary" onclick={createLayout}>Create a layout</button>
  </section>
{:else if layout}
  <div class="bar">
    <label class="picker">
      <span class="visually-hidden">Layout</span>
      <select value={layout.name} onchange={(e) => choose((e.target as HTMLSelectElement).value)}>
        {#each show.layouts as l (l.name)}
          <option value={l.name}>{l.name}</option>
        {/each}
      </select>
    </label>
    <!-- @req FR-505, FR-386 -->
    <div class="tabs" role="tablist">
      {#each pageTabs(layout) as { index: i, name } (name)}
        <button
          type="button"
          role="tab"
          aria-selected={i === current}
          onclick={() => {
            page = i;
            selected = undefined;
            confirmDelete = false;
          }}
        >
          {name}
        </button>
      {/each}
      {#if editing}
        <!-- @req FR-383 -->
        <button type="button" onclick={() => apply(addPage(layout!))} aria-label="Add a page">
          +
        </button>
      {/if}
    </div>
    {#if !editing}
      <!-- @req FR-545, FR-041 -->
      <button
        type="button"
        class="lock"
        aria-label="Hold to edit this page"
        title="Hold to edit"
        onpointerdown={holdStart}
        onpointerup={holdEnd}
        onpointerleave={holdEnd}
        oncontextmenu={(e) => e.preventDefault()}
      >
        🔒
      </button>
    {/if}
  </div>

  {#if editing}
    <!-- @req FR-545 -->
    <div class="editbar" role="status">
      <span>Edit mode · page “{shownPage?.name}” · changes are saved at once</span>
      <button type="button" onclick={stopEditing}>Done</button>
    </div>
    <div class="page-tools">
      <!-- @req FR-385 -->
      <input
        type="text"
        value={shownPage?.name}
        aria-label="Page name"
        onchange={(e) => apply(renamePage(layout!, current, (e.target as HTMLInputElement).value))}
      />
      <!-- @req FR-386 -->
      <button
        type="button"
        aria-label="Move page left"
        disabled={current === 0}
        onclick={() => apply(movePage(layout!, current, -1))}
      >
        ←
      </button>
      <button
        type="button"
        aria-label="Move page right"
        disabled={current >= layout.pages.length - 1}
        onclick={() => apply(movePage(layout!, current, 1))}
      >
        →
      </button>
      <!-- @req FR-384 -->
      <button type="button" onclick={() => apply(duplicatePage(layout!, current))}>
        Duplicate page
      </button>
      <!-- @req FR-387 -->
      {#if canDeletePage(layout)}
        <button type="button" class="danger" onclick={askDelete}>Delete page</button>
      {/if}
      <span class="spacer"></span>
      <button type="button" onclick={createLayout}>New layout</button>
      <button
        type="button"
        onclick={() => {
          send({ type: "DeleteLayout", name: layout!.name });
          stopEditing();
        }}
      >
        Delete layout
      </button>
    </div>
    {#if confirmDelete}
      <!-- @req FR-387 -->
      <div class="confirm" role="alertdialog" aria-label="Delete page">
        <span>
          Delete page “{shownPage?.name}” with {shownPage?.controls.length} control{shownPage
            ?.controls.length === 1
            ? ""
            : "s"}?
        </span>
        <button
          type="button"
          class="danger"
          onclick={() => {
            confirmDelete = false;
            apply(deletePage(layout!, current));
          }}
        >
          Delete
        </button>
        <button type="button" onclick={() => (confirmDelete = false)}>Cancel</button>
      </div>
    {/if}
    {#if leftOut}
      <!-- @req FR-544 -->
      <p class="notice" role="status">
        {leftOut}
        <button type="button" class="plain" onclick={() => apply(dismissLeftOut(layout!, current))}>
          Dismiss
        </button>
      </p>
    {/if}
  {/if}

  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  <div class={["workspace", { editing }]}>
    {#if editing}
      <!-- @req FR-388 -->
      <aside class="drawer" aria-label="Drawer">
        <div class="drawer-tabs" role="tablist">
          {#each DRAWER_TABS as t (t)}
            <button type="button" role="tab" aria-selected={tab === t} onclick={() => (tab = t)}>
              {t}
            </button>
          {/each}
        </div>
        <ul class="items">
          {#each drawerItems(show, tab) as { name, item } (name)}
            <li>
              <button
                type="button"
                class={["item", { armed: armed === item }]}
                aria-pressed={armed === item}
                title="Drag onto the page, or tap and then tap a cell"
                onpointerdown={(e) => begin(e, { type: "item", item, name })}
                onkeydown={(e) => armKey(e, item)}
              >
                {name}
                {#if item.type === "Kind"}
                  <small>{kindInfo(item.kind).w} × {kindInfo(item.kind).h}</small>
                {/if}
              </button>
            </li>
          {:else}
            <li class="none">No {tab.toLowerCase()} in this project yet.</li>
          {/each}
        </ul>
        {#if armed}
          <p class="hint">Tap a cell to place it, or a control to add it as a target.</p>
        {/if}
      </aside>
    {/if}

    <div class="page-area">
      <!-- @req FR-382, FR-504 -->
      <div
        bind:this={grid}
        class={["grid", { compact }]}
        style:grid-template-columns={`repeat(${compact ? 4 : COLUMNS}, minmax(0, 1fr))`}
        style:grid-template-rows={`repeat(${rows}, minmax(var(--cell-h), 1fr))`}
      >
        {#if editing && shownPage}
          {#each freeCells(shownPage) as cell (`${cell.x}:${cell.y}`)}
            <button
              type="button"
              class={["cell", { hover: hover?.x === cell.x && hover?.y === cell.y }]}
              style:grid-column={`${cell.x} / span 1`}
              style:grid-row={`${cell.y} / span 1`}
              aria-label={`Empty cell, column ${cell.x}, row ${cell.y}`}
              onclick={() => {
                if (!dropArmed(cell.x, cell.y)) selected = undefined;
              }}
            ></button>
          {/each}
        {/if}
        {#each placed as control, i (control.name)}
          <div
            class={["control", { selected: editing && selected === i }]}
            style:grid-column={`${control.x} / span ${control.w}`}
            style:grid-row={`${control.y} / span ${control.h}`}
          >
            {#if editing}
              <!-- @req FR-389, FR-394 -->
              <button
                type="button"
                class="pick"
                style:--kind={colourOf(control)}
                aria-label={`${labelOf(control, show)}: select; drag or arrow keys move, shift and arrow keys resize`}
                onpointerdown={(e) => {
                  if (!armed) grabControl(e, i, control);
                }}
                onclick={() => {
                  if (!dropArmed(control.x, control.y)) selected = i;
                }}
                onkeydown={(e) => keyControl(e, i, control)}
              >
                <strong>{labelOf(control, show)}</strong>
                <small>{kindInfo(control.kind).name} · {control.w} × {control.h}</small>
              </button>
              <!-- @req FR-395 -->
              <span
                class="resize"
                role="presentation"
                title="Drag to resize"
                onpointerdown={(e) => {
                  e.stopPropagation();
                  selected = i;
                  begin(e, { type: "resize", index: i });
                }}
              ></span>
            {:else}
              <LiveControl {control} {show} {selection} {send} />
            {/if}
          </div>
        {/each}
      </div>

      {#if editing && selected !== undefined && shownPage?.controls[selected]}
        <ControlProperties
          {layout}
          page={current}
          index={selected}
          {show}
          {selection}
          {send}
          onedit={apply}
          onclose={() => (selected = undefined)}
        />
      {/if}
    </div>
  </div>

  {#if drag?.type === "item" && ghost}
    <div class="ghost" style:left={`${ghost.x}px`} style:top={`${ghost.y}px`}>{drag.name}</div>
  {/if}
{/if}

<style>
  /* Shared tokens and base styles: app.css (ADR-0042). */
  .empty p {
    color: var(--muted);
  }
  .bar {
    display: flex;
    align-items: center;
    gap: var(--gap);
    margin: 0 0 10px;
    padding-bottom: var(--gap);
    border-bottom: 1px solid var(--line);
  }
  .picker select {
    max-width: 9rem;
  }
  .tabs {
    flex: 1;
    min-width: 0;
    display: flex;
    gap: 2px;
    padding-block: 4px;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
  }
  .tabs button,
  .drawer-tabs button {
    background: transparent;
    border-color: transparent;
    color: var(--muted);
  }
  .tabs button[aria-selected="true"],
  .drawer-tabs button[aria-selected="true"] {
    background: var(--accent-bg);
    border-color: var(--accent);
    color: var(--accent);
  }
  .lock {
    min-width: var(--live-h);
    min-height: var(--live-h);
    padding: 0;
    user-select: none;
    -webkit-user-select: none;
    touch-action: none;
  }
  .editbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--gap);
    margin: 0 0 10px;
    padding: 4px var(--pad);
    background: var(--accent);
    color: var(--accent-ink);
    font-weight: 600;
    font-size: var(--fs-small);
    border-radius: var(--radius);
  }
  .editbar button {
    background: var(--accent-ink);
    color: var(--accent);
    border-color: var(--accent-ink);
  }
  .page-tools,
  .confirm {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--gap);
    margin-bottom: 10px;
  }
  .spacer {
    flex: 1;
  }
  .confirm {
    padding: 6px var(--pad);
    border: 1px solid var(--danger-line);
    border-radius: var(--radius);
    background: var(--danger-bg);
  }
  .notice {
    margin: 0 0 10px;
    color: var(--info);
    font-size: var(--fs-small);
  }
  .error {
    margin-bottom: 10px;
  }
  .workspace {
    display: flex;
    gap: var(--pad);
    align-items: flex-start;
  }
  .drawer {
    width: 180px;
    flex: none;
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    padding: var(--gap);
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  .drawer-tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
  }
  .drawer-tabs button {
    padding: 0 6px;
    font-size: var(--fs-small);
  }
  .items {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 60vh;
    overflow-y: auto;
  }
  .item {
    width: 100%;
    justify-content: space-between;
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
    cursor: grab;
  }
  .item.armed {
    border-color: var(--accent);
    color: var(--accent);
  }
  .item small,
  .none,
  .hint {
    color: var(--muted);
    font-size: var(--fs-label);
  }
  .hint {
    margin: 0;
  }
  .page-area {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--pad);
  }
  .grid {
    display: grid;
    gap: 4px;
  }
  .cell {
    height: 100%;
    min-height: var(--cell-h);
    border: 1px dashed var(--line-strong);
    background: transparent;
  }
  .cell.hover {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  .control {
    position: relative;
    min-width: 0;
    display: flex;
  }
  .control > :global(*) {
    flex: 1;
    min-width: 0;
  }
  .pick {
    height: 100%;
    flex-direction: column;
    gap: 2px;
    padding: 4px;
    background: var(--surface);
    border: 1px solid var(--control-line);
    border-top: 3px solid var(--kind);
    font-weight: 600;
    white-space: normal;
    overflow: hidden;
    touch-action: none;
    cursor: move;
  }
  .control.selected .pick {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  .pick small {
    font-size: var(--fs-label);
    font-weight: 400;
    color: var(--muted);
  }
  .resize {
    position: absolute;
    right: 0;
    bottom: 0;
    width: 16px;
    height: 16px;
    flex: none;
    cursor: nwse-resize;
    touch-action: none;
    background: linear-gradient(135deg, transparent 50%, var(--accent) 50%);
    border-bottom-right-radius: var(--radius);
  }
  .ghost {
    position: fixed;
    z-index: 50;
    transform: translate(-50%, -120%);
    padding: 4px 8px;
    border: 1px solid var(--accent);
    border-radius: var(--radius);
    background: var(--accent-bg);
    color: var(--accent);
    font-size: var(--fs-small);
    pointer-events: none;
  }
  @media (max-width: 1023px) {
    .workspace.editing {
      flex-direction: column;
      align-items: stretch;
    }
    .drawer {
      width: auto;
    }
    .items {
      flex-direction: row;
      flex-wrap: wrap;
      max-height: 30vh;
    }
    .items li {
      flex: 1 1 8rem;
    }
  }
</style>
