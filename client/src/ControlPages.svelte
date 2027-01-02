<script lang="ts">
  import Confirm from "./components/Confirm.svelte";
  // Control pages with individual grids (ADR-0188), reflowed to 4 columns
  // on the phone (FR-504). Edit mode starts only by holding the lock
  // (FR-545); then the Controls library offers control kinds and project items to drag
  // onto the page (FR-1620), and controls move and resize by dragging.
  import { untrack, type Snippet } from "svelte";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { Control } from "./protocol/Control";
  import type { Layout } from "./protocol/Layout";
  import type { State } from "./protocol/State";
  import {
    chooseLayout,
    chosenLayout,
    editMessage,
    pageTabs,
    phoneGrid,
    stepPage,
  } from "./lib/controlpages";
  import {
    MIN_SIZE,
    MAX_SIZE,
    pageSize,
    resizePage,
    addPage,
    canDeletePage,
    colourOf,
    deleteNeedsConfirmation,
    deletePage,
    dismissLeftOut,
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
    type Edit,
  } from "./lib/pages";
  import ControlsLibrary from "./components/ControlsLibrary.svelte";
  import { standardControlsHint } from "./lib/displays";
  import { linkedCopy, placementCount, shareEdit } from "./lib/placements";
  import { rememberedLevel } from "./lib/controls";
  import { messages } from "./lib/messages.svelte";
  import { onPageRequest } from "./lib/navigate";
  import PlacementMark from "./components/PlacementMark.svelte";
  import ControlProperties from "./components/ControlProperties.svelte";
  import LiveControl from "./components/LiveControl.svelte";
  import ViewBar, { CLOSE_MENU, type PanelToggle } from "./components/ViewBar.svelte";
  import { panelOpen, storePanel, storedTab, storeTab } from "./lib/viewbar";

  let {
    show,
    selection,
    send,
    phone = false,
    editing = $bindable(false),
    toggles = [],
    panel,
    docked = false,
    onproperties,
    ontempo,
    onconnections,
  }: {
    show: State;
    selection: number[];
    send: (message: ClientMessage) => void;
    /** The phone layout: controls in 4 columns in page order (FR-504). */
    phone?: boolean;
    editing?: boolean;
    /** The toggles of the right panels (Scenes, Palettes, Position). */
    toggles?: PanelToggle[];
    /** The open right panel, beside the page. */
    panel?: Snippet | undefined;
    /** The right panel stands beside the page and takes the place of the properties. */
    docked?: boolean;
    /** A control was selected in edit mode: its properties are to be shown (FR-1268). */
    onproperties?: () => void;
    /** Opens "Tempo and launch" (FR-1263); without it the menu has no such entry. */
    ontempo?: (() => void) | undefined;
    /** Opens the connection matrix (FR-435). */
    onconnections?: () => void;
  } = $props();

  const HOLD_MS = 600;

  // Which layout this device shows (FR-042); bumped when the choice changes.
  let choice = $state(0);
  const layout: Layout | undefined = $derived.by(() => {
    void choice;
    return chosenLayout(localStorage, show.layouts);
  });

  // @req FR-1082: the page shown last on this device.
  const kept = storedTab("Live");
  let page = $state(
    untrack(() => {
      const pages = chosenLayout(localStorage, show.layouts)?.pages ?? [];
      return Math.max(
        0,
        pages.findIndex((p) => `page:${p.name}` === kept),
      );
    }),
  );
  let selected: number | undefined = $state();
  // @req FR-1620, FR-1087: only the panel beside the page remembers its state.
  let beside = $state(panelOpen("Live", "left", true));
  let drawer = $state(false);
  const libraryOpen = $derived(docked ? beside : drawer);
  function toggleLibrary() {
    if (docked) {
      beside = !beside;
      storePanel("Live", "left", beside);
    } else drawer = !drawer;
  }

  // A library item chosen by a tap. The next tap on a cell drops it there.
  type Picked = { item: DrawerItem; name: string };
  let armed: Picked | undefined = $state();
  function arm(pick: Picked) {
    armed = armed?.item.type === pick.item.type && armed.name === pick.name ? undefined : pick;
    drawer = false;
  }
  let confirmDelete = $state(false);

  // @req FR-1268: one right panel at a time; an opened panel ends the selection.
  $effect(() => {
    if (docked && panel) untrack(() => (selected = undefined));
  });

  function select(index: number) {
    selected = index;
    onproperties?.();
  }

  // @req FR-1062: a button of this device asks for a page.
  $effect(() =>
    onPageRequest((request) => {
      // @req FR-1271, FR-1272
      if (request.step !== undefined) {
        step(request.step);
        return;
      }
      // @req FR-1260: an old request for the Session page shows nothing.
      if (request.page === undefined) return;
      // @req FR-1082
      const found = layout?.pages.findIndex((p) => p.name === request.page) ?? -1;
      if (found < 0) return;
      storeTab("Live", `page:${request.page}`);
      page = found;
      selected = undefined;
    }),
  );

  const current = $derived(layout ? Math.min(page, Math.max(layout.pages.length - 1, 0)) : 0);
  const shownPage = $derived(layout?.pages[current]);
  // @req FR-504: on the phone, controls in 4 columns in page order while not editing.
  const compact = $derived(phone && !editing);
  const placed = $derived(
    shownPage ? (compact ? phoneGrid(shownPage.controls) : shownPage.controls) : [],
  );
  const dimensions = [
    { key: "columns", label: "Columns", unit: "column" },
    { key: "rows", label: "Rows", unit: "row" },
  ] as const;
  const size = $derived(pageSize(shownPage));
  const columns = $derived(compact ? 4 : size.columns);
  const rows = $derived(compact ? Math.max(2, ...placed.map((c) => c.y + c.h - 1)) : size.rows);
  const leftOut = $derived(leftOutText(shownPage));
  // @req FR-544, FR-1613: while editing, the bar says what did not fit the page.
  $effect(() => {
    if (!editing || !leftOut) return;
    return messages.hint(leftOut, {
      label: "Dismiss",
      run: () => apply(dismissLeftOut(layout!, current)),
    });
  });

  // @req FR-1624, FR-042
  function choose(name: string) {
    chooseLayout(localStorage, name);
    choice += 1;
    page = 0;
    storeTab(
      "Live",
      `page:${show.layouts.find((l) => l.name === name)?.pages[0]?.name ?? "Page 1"}`,
    );
    selected = undefined;
    armed = undefined;
    confirmDelete = false;
  }

  // @req FR-1624, FR-1615
  function createLayout() {
    const previous = layout;
    let n = show.layouts.length + 1;
    while (show.layouts.some((l) => l.name === `Layout ${n}`)) n++;
    const name = `Layout ${n}`;
    send({ type: "SetLayout", layout: newLayout(name) });
    messages.confirm(
      `Layout “${name}” added.` +
        (previous ? ` “${previous.name}” is still in the list of layouts.` : ""),
    );
    choose(name);
    editing = true;
  }

  // Every edit is saved at once for every device, only in edit mode (FR-041).
  function apply(edit: Edit) {
    // @req FR-1613
    if (edit.error) messages.error(edit.error);
    const message = editMessage(editing, { layout: edit.layout, error: edit.error });
    if (!message) return;
    // @req FR-718: a change at one placement goes to all of them.
    for (const changed of shareEdit(show.layouts, edit.layout)) {
      send({ type: "SetLayout", layout: changed });
    }
    if (edit.page !== undefined) page = edit.page;
    if (edit.selected === undefined) selected = undefined;
    else select(edit.selected);
  }

  /** An edit that adds a page, with its confirmation. */
  // @req FR-1615
  function addedPage(edit: Edit) {
    apply(edit);
    const name = edit.layout.pages[edit.page ?? -1]?.name;
    if (!edit.error && editing && name) messages.confirm(`Page “${name}” added.`);
  }

  // @req FR-717
  function placeCopy(to: string, toPage: number) {
    const control = shownPage?.controls[selected ?? -1];
    if (!layout || !control || selected === undefined || !editing) return;
    const result = linkedCopy(show.layouts, layout.name, current, selected, to, toPage);
    if (result.error) messages.error(result.error);
    for (const changed of result.layouts) send({ type: "SetLayout", layout: changed });
    const level = rememberedLevel(control, show);
    if (!result.error && result.name !== control.name && level !== undefined) {
      send({ type: "SetControlLevel", control: result.name, level });
    }
  }

  // @req FR-545: edit mode starts only by holding the Edit page button.
  let holdTimer: ReturnType<typeof setTimeout> | undefined;
  let holdHint = $state(false);
  function holdStart(button: EventTarget) {
    if (holdTimer) return;
    holdTimer = setTimeout(() => {
      // The button may stand in the ⋯ menu, which closes now.
      button.dispatchEvent(new Event(CLOSE_MENU, { bubbles: true }));
      editing = true;
      holdHint = false;
      holdTimer = undefined;
    }, HOLD_MS);
  }
  /** A release before the time is up tells the operator to hold the button. */
  function holdEnd(released = false) {
    if (holdTimer) {
      clearTimeout(holdTimer);
      if (released) {
        holdHint = true;
        setTimeout(() => (holdHint = false), 3000);
      }
    }
    holdTimer = undefined;
  }
  function holdKey(event: KeyboardEvent, down: boolean) {
    if (event.key !== "Enter" && event.key !== " ") return;
    event.preventDefault();
    if (down && !event.repeat) holdStart(event.currentTarget!);
    if (!down) holdEnd(true);
  }
  /** Press and hold on the Edit page button, in the bar or in its menu. */
  // @req FR-545, FR-1094
  function holdable(button: HTMLElement) {
    button.style.touchAction = "none";
    button.style.userSelect = "none";
    const listeners: [string, (event: Event) => void][] = [
      ["pointerdown", () => holdStart(button)],
      ["pointerup", () => holdEnd(true)],
      ["pointerleave", () => holdEnd()],
      ["keydown", (e) => holdKey(e as KeyboardEvent, true)],
      ["keyup", (e) => holdKey(e as KeyboardEvent, false)],
      ["contextmenu", (e) => e.preventDefault()],
    ];
    for (const [type, listener] of listeners) button.addEventListener(type, listener);
    return () => {
      for (const [type, listener] of listeners) button.removeEventListener(type, listener);
    };
  }

  // @req FR-1094, FR-1260: the page tabs; the Session page has none.
  const tabs = $derived(
    layout ? pageTabs(layout).map((t) => ({ id: `page:${t.name}`, label: t.name })) : [],
  );
  const chosenTab = $derived(`page:${shownPage?.name}`);
  function pickTab(id: string) {
    storeTab("Live", id);
    page = pageTabs(layout!).find((t) => `page:${t.name}` === id)?.index ?? 0;
    selected = undefined;
    confirmDelete = false;
  }

  // @req FR-1270: the page after or before, in a circle; also in edit mode.
  function step(delta: 1 | -1) {
    const pages = layout?.pages ?? [];
    const next = pages[stepPage(pages.length, current, delta)];
    if (next) pickTab(`page:${next.name}`);
  }

  function stopEditing() {
    editing = false;
    drawer = false;
    holdHint = false;
    selected = undefined;
    armed = undefined;
    confirmDelete = false;
  }

  /** The question asked in the page. */
  let ask = $state<{
    question: string;
    action: string;
    danger?: boolean;
    value?: string;
    yes: (typed: string) => void;
  }>();

  // @req FR-1485
  function deleteLayout() {
    const name = layout!.name;
    ask = {
      question: `Delete the layout “${name}”? This cannot be undone.`,
      action: "Delete layout",
      danger: true,
      yes: () => {
        send({ type: "DeleteLayout", name });
        stopEditing();
      },
    };
  }

  // @req FR-387
  function askDelete() {
    if (!layout) return;
    if (deleteNeedsConfirmation(layout, current)) confirmDelete = true;
    else apply(deletePage(layout, current));
  }

  // ---- Dragging (FR-390 to FR-394, FR-1622) ----
  let grid: HTMLDivElement | undefined = $state();
  type Drag =
    | ({ type: "item" } & Picked)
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
    const x = Math.min(columns, Math.floor(((clientX - box.left) / box.width) * columns) + 1);
    const y = Math.min(rows, Math.floor(((clientY - box.top) / box.height) * rows) + 1);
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
    if (!dragged && drag.type === "item") {
      // A vertical swipe on the library scrolls its list.
      if (
        event.pointerType === "touch" &&
        Math.abs(event.clientY - startAt.y) > Math.abs(event.clientX - startAt.x)
      )
        return;
      armed = undefined;
    }
    dragged = true;
    ghost = { x: event.clientX, y: event.clientY };
    hover = cellAt(event.clientX, event.clientY);
  }

  function cancelDrag() {
    window.removeEventListener("pointermove", follow);
    window.removeEventListener("pointerup", finish);
    window.removeEventListener("pointercancel", cancelDrag);
    drag = undefined;
    ghost = undefined;
    hover = undefined;
  }

  // @req FR-1620: a drawer stays under the finger until the item's click, which
  // would otherwise reach the page beneath. A key press sends a click only.
  function clickItem(pick: Picked, keyboard: boolean) {
    if (keyboard || (!docked && !dragged)) arm(pick);
  }

  function finish(event: PointerEvent) {
    const d = drag;
    const moved = dragged;
    cancelDrag();
    if (!d || !layout) return;
    if (!moved) {
      if (d.type !== "item") select(d.index);
      else if (docked) arm(d);
      return;
    }
    if (d.type === "item") drawer = false;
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
    apply(dropItem(layout, current, x, y, armed.item));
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
</script>

{#snippet layouts()}
  <!-- @req FR-1624 -->
  <select
    class="layouts"
    aria-label="Layout"
    value={layout?.name}
    onchange={(event) => choose(event.currentTarget.value)}
  >
    {#each show.layouts as option (option.name)}
      <option value={option.name}>{option.name}</option>
    {/each}
  </select>
{/snippet}

{#snippet addPageTab()}
  {#if editing && layout}
    <!-- @req FR-383 -->
    <button
      type="button"
      class="add"
      onclick={() => addedPage(addPage(layout!))}
      aria-label="Add a page"
      title="Add page"
    >
      +
    </button>
  {/if}
{/snippet}

{#snippet status()}
  {#if editing}
    <!-- @req FR-545, FR-1094 -->
    <span role="status">Editing page</span>
  {:else if holdHint}
    <span role="status">Hold the button to edit this page.</span>
  {/if}
{/snippet}

{#snippet editHint()}
  <!-- @req FR-545, FR-1086 -->
  <span>
    Drag from the Controls panel onto an empty cell to add a control, or onto a control to add a
    target. Drag controls to move them.
  </span>
{/snippet}

<div class="cp">
  <!-- @req FR-505, FR-386, FR-1080, FR-1090, FR-1094 -->
  <ViewBar
    label="Live"
    left={editing && layout
      ? { label: "Controls", pressed: libraryOpen, onToggle: toggleLibrary }
      : undefined}
    filters={show.layouts.length > 1 ? layouts : undefined}
    tabs={{
      label: "Pages",
      items: tabs,
      chosen: chosenTab,
      onPick: pickTab,
      trailing: addPageTab,
      // @req FR-1269
      ...(layout ? { step: { what: "page", previous: () => step(-1), next: () => step(1) } } : {}),
    }}
    status={editing || holdHint ? status : undefined}
    help={editing ? editHint : undefined}
    actions={layout && !editing
      ? [
          {
            label: "Edit page",
            ariaLabel: "Hold to edit this page",
            title: "Hold to edit",
            run: () => {},
            attach: holdable,
          },
        ]
      : []}
    primary={editing ? { label: "Done", run: stopEditing } : undefined}
    menu={[
      // @req FR-1263
      ...(ontempo ? [{ label: "Tempo and launch", run: ontempo }] : []),
      { label: "Connections", run: () => onconnections?.() },
    ]}
    right={toggles}
  />

  <!-- A drawer stays in the page while an item is dragged out of it. -->
  <div class={["under", { lifting: drag?.type === "item" && ghost }]}>
    {#if editing && layout}
      <ControlsLibrary
        {show}
        {docked}
        open={libraryOpen}
        {armed}
        onclose={() => (drawer = false)}
        onarm={clickItem}
        ongrab={(event, pick) => begin(event, { type: "item", ...pick })}
      />
    {/if}
    <div class="body">
      {#if editing && armed}
        <!-- @req FR-1620 -->
        <div class="armed">
          <span role="status">
            “{armed.name}” is chosen. Press a cell to place it, or a control to add it as a target.
          </span>
          <button type="button" onclick={() => (armed = undefined)}>Cancel</button>
        </div>
      {/if}
      {#if show.layouts.length === 0}
        <section class="empty">
          <h2>Live</h2>
          <p>
            No layout yet. Each page starts with 8 columns and 6 rows. Change its size in the Page
            panel.
          </p>
          <button type="button" class="primary" onclick={createLayout}>+ New layout</button>
        </section>
      {:else if layout}
        <div class="area">
          <div class="center">
            <div class={["stage", { editing }]}>
              <!-- @req FR-1622, FR-504 -->
              <div
                bind:this={grid}
                class={["grid", { compact }]}
                style:--columns={columns}
                style:--rows={rows}
                style:grid-template-columns={`repeat(${columns}, minmax(0, 1fr))`}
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
                {#each placed as control, i (`${control.name}:${control.x}:${control.y}`)}
                  <div
                    class={["control", { selected: editing && selected === i }]}
                    style:grid-column={`${control.x} / span ${control.w}`}
                    style:grid-row={`${control.y} / span ${control.h}`}
                  >
                    {#if editing}
                      <!-- @req FR-389, FR-394 -->
                      <div class="preview" inert aria-hidden="true">
                        <LiveControl {control} {show} {selection} {send} phone={compact} editing />
                      </div>
                      <button
                        type="button"
                        class="pick"
                        style:--kind={colourOf(control)}
                        aria-label={`${labelOf(control, show)}: select; drag or arrow keys move, shift and arrow keys resize`}
                        onpointerdown={(e) => {
                          if (!armed) grabControl(e, i, control);
                        }}
                        onclick={() => {
                          if (!dropArmed(control.x, control.y)) select(i);
                        }}
                        onkeydown={(e) => keyControl(e, i, control)}
                      >
                        <span class="visually-hidden">
                          {labelOf(control, show)} · {kindInfo(control.kind).name} · {control.w} × {control.h}
                        </span>
                      </button>
                      <!-- @req FR-1622 -->
                      <span
                        class="resize"
                        role="presentation"
                        title="Drag to resize"
                        onpointerdown={(e) => {
                          e.stopPropagation();
                          select(i);
                          begin(e, { type: "resize", index: i });
                        }}
                      ></span>
                    {:else}
                      <LiveControl {control} {show} {selection} {send} phone={compact} />
                    {/if}
                    <PlacementMark count={placementCount(show.layouts, control)} />
                  </div>
                {/each}
              </div>
            </div>
          </div>

          {#if editing && !(docked && panel)}
            {#if selected !== undefined && shownPage?.controls[selected]}
              <ControlProperties
                {layout}
                page={current}
                index={selected}
                {show}
                {selection}
                {send}
                onedit={apply}
                oncopy={placeCopy}
                onclose={() => (selected = undefined)}
                onmatrix={onconnections}
              />
            {:else}
              <aside class="side" aria-label="Page">
                <div class="side-head">
                  <h2>Page</h2>
                  <span class="sub">
                    {shownPage?.controls.length} controls · select a control to link it
                  </span>
                </div>
                <div class="side-body">
                  <!-- @req FR-385 -->
                  <label class="field">
                    Name
                    <input
                      type="text"
                      value={shownPage?.name}
                      aria-label="Page name"
                      onchange={(e) =>
                        apply(renamePage(layout!, current, (e.target as HTMLInputElement).value))}
                    />
                  </label>
                  <!-- @req FR-1622, FR-1623 -->
                  <div class="field">
                    <span>Size</span>
                    {#each dimensions as { key, label, unit }}
                      <div class="size-row">
                        <span>{label}</span>
                        <button
                          type="button"
                          aria-label={`Remove ${unit}`}
                          disabled={size[key] <= MIN_SIZE}
                          onclick={() => apply(resizePage(layout!, current, key, -1))}
                        >
                          −
                        </button>
                        <span>{size[key]}</span>
                        <button
                          type="button"
                          aria-label={`Add ${unit}`}
                          disabled={size[key] >= MAX_SIZE[key]}
                          onclick={() => apply(resizePage(layout!, current, key, 1))}
                        >
                          +
                        </button>
                      </div>
                    {/each}
                  </div>
                  <!-- @req FR-386 -->
                  <div class="field">
                    <span>Order</span>
                    <div class="two">
                      <button
                        type="button"
                        aria-label="Move page left"
                        disabled={current === 0}
                        onclick={() => apply(movePage(layout!, current, -1))}
                      >
                        ← Move left
                      </button>
                      <button
                        type="button"
                        aria-label="Move page right"
                        disabled={current >= layout.pages.length - 1}
                        onclick={() => apply(movePage(layout!, current, 1))}
                      >
                        Move right →
                      </button>
                    </div>
                  </div>
                  <div class="field">
                    <span>Standard controls</span>
                    <!-- @req FR-906 -->
                    <span class="help">{standardControlsHint()}</span>
                  </div>
                  <div class="field">
                    <span>Layout</span>
                    <div class="two">
                      <button type="button" onclick={createLayout}>+ New layout</button>
                      <button type="button" class="danger" onclick={deleteLayout}>
                        Delete layout
                      </button>
                    </div>
                  </div>
                  {#if confirmDelete}
                    <!-- @req FR-387 -->
                    <div class="confirm" role="alertdialog" aria-label="Delete page">
                      <span>
                        Delete page “{shownPage?.name}” with {shownPage?.controls.length} control{shownPage
                          ?.controls.length === 1
                          ? ""
                          : "s"}? This cannot be undone.
                      </span>
                      <div class="two">
                        <button
                          type="button"
                          class="danger solid"
                          onclick={() => {
                            confirmDelete = false;
                            apply(deletePage(layout!, current));
                          }}
                        >
                          Delete page
                        </button>
                        <button type="button" onclick={() => (confirmDelete = false)}>
                          Cancel
                        </button>
                      </div>
                    </div>
                  {/if}
                </div>
                <div class="side-foot">
                  <!-- @req FR-384 -->
                  <button type="button" onclick={() => addedPage(duplicatePage(layout!, current))}>
                    Duplicate page
                  </button>
                  <!-- @req FR-387 -->
                  <button
                    type="button"
                    class="danger"
                    disabled={!canDeletePage(layout)}
                    onclick={askDelete}
                  >
                    Delete page
                  </button>
                </div>
              </aside>
            {/if}
          {/if}
        </div>
      {/if}
    </div>
    {@render panel?.()}
  </div>
</div>

{#if drag?.type === "item" && ghost}
  <div class="ghost" style:left={`${ghost.x}px`} style:top={`${ghost.y}px`}>{drag.name}</div>
{/if}

{#if ask}
  <Confirm
    question={ask.question}
    action={ask.action}
    danger={ask.danger}
    value={ask.value}
    onyes={(typed) => {
      const asked = ask;
      ask = undefined;
      asked?.yes(typed);
    }}
    onno={() => (ask = undefined)}
  />
{/if}

<style>
  /* Shared tokens and base styles: app.css (ADR-0090). Board: Live (UI prototype 2). */
  .cp {
    height: 100%;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .empty {
    padding: var(--pad);
  }
  .empty p {
    color: var(--muted);
  }
  .under {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  /* Invisible and open to pointers, so that every cell can be reached. */
  .under.lifting > :global(.backdrop),
  .under.lifting > :global(.sheet) {
    opacity: 0;
    pointer-events: none;
  }
  .armed {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--gap);
    padding: 6px 12px;
    border-bottom: 1px solid var(--accent);
    background: var(--accent-bg);
    font-size: var(--fs-small);
  }
  .armed button {
    flex: none;
  }
  @media (pointer: coarse) {
    .armed button {
      min-height: var(--touch);
    }
  }
  .body {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  /* The "+" at the end of the page tabs. */
  :global(.viewbar .vb-seg) .add {
    width: 34px;
    border: 1px dashed var(--accent-line);
    color: var(--accent-text);
    font-size: 20px;
  }
  .area {
    flex: 1;
    min-height: 0;
    display: flex;
    overflow: auto;
  }
  .center {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .stage {
    flex: 1;
    min-height: 0;
    padding: 12px;
    box-sizing: border-box;
    overflow: auto;
  }
  .grid {
    height: 100%;
    display: grid;
    gap: 8px;
  }
  .grid:not(.compact) {
    min-width: calc(var(--columns) * (44px + 8px) - 8px);
    min-height: calc(var(--rows) * (var(--cell-h) + 8px) - 8px);
  }
  .cell {
    height: 100%;
    min-height: var(--cell-h);
    padding: 0;
    border: 2px dashed var(--line);
    border-radius: 10px;
    background: transparent;
  }
  .cell.hover {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  .control {
    position: relative;
    min-width: 0;
    min-height: 0;
    display: flex;
    border-radius: 10px;
  }
  .control > :global(*) {
    flex: 1;
    min-width: 0;
  }
  .preview {
    pointer-events: none;
    display: flex;
  }
  .preview > :global(*) {
    flex: 1;
    min-width: 0;
  }
  .pick {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    border-radius: 10px;
    background: transparent;
    touch-action: none;
    cursor: move;
  }
  .control.selected {
    outline: 2px solid var(--accent);
    outline-offset: -1px;
  }
  .control:not(:hover, .selected) .resize {
    display: none;
  }
  .resize {
    position: absolute;
    right: 0;
    bottom: 0;
    width: 18px;
    height: 18px;
    flex: none;
    cursor: nwse-resize;
    touch-action: none;
    background: linear-gradient(135deg, transparent 50%, var(--accent) 50%);
    border-bottom-right-radius: 10px;
  }
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .layouts {
    max-width: 12rem;
    min-height: 40px;
    font-size: 13px;
  }
  .side {
    flex: none;
    width: 340px;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    border-left: 1px solid var(--line);
    background: var(--surface);
  }
  .side-head {
    padding: 14px 16px;
    border-bottom: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .side-head h2 {
    margin: 0;
  }
  .sub {
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .side-body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: var(--fs-small);
    font-weight: 600;
    color: var(--muted);
  }
  .field input {
    font-size: var(--fs);
    font-weight: 400;
  }
  .help {
    font-weight: 400;
    line-height: 1.45;
  }
  .size-row {
    display: grid;
    grid-template-columns: 1fr 44px 2em 44px;
    align-items: center;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
  .size-row button {
    min-height: 44px;
  }
  .size-row > span:first-child {
    text-align: left;
  }
  .two {
    display: flex;
    gap: 6px;
  }
  .two > button {
    flex: 1;
  }
  .confirm {
    padding: 12px;
    border-radius: 8px;
    border: 1px solid var(--danger-line);
    background: var(--danger-bg);
    display: flex;
    flex-direction: column;
    gap: 10px;
    color: var(--danger);
    font-size: 13px;
    line-height: 1.4;
  }
  .side-foot {
    padding: 12px 16px;
    border-top: 1px solid var(--line);
    display: flex;
    gap: 8px;
  }
  .side-foot button {
    flex: 1;
    min-height: 44px;
  }
  .side-foot .danger {
    background: transparent;
  }
  .ghost {
    position: fixed;
    z-index: 50;
    transform: translate(-50%, -120%);
    padding: 4px 8px;
    border: 1px solid var(--accent);
    border-radius: var(--radius);
    background: var(--accent-bg);
    color: var(--accent-text);
    font-size: var(--fs-small);
    pointer-events: none;
  }
  @media (max-width: 1023px) {
    .area {
      flex-direction: column;
    }
    .side {
      width: auto;
      border-left: 0;
      border-top: 1px solid var(--line);
    }
  }
</style>
