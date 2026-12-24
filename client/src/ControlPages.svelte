<script lang="ts">
  // Control pages on a grid of cells, edited in a guarded edit mode (US-014, ADR-0022).
  import type { State } from "./protocol/State";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { Control } from "./protocol/Control";
  import type { ControlKind } from "./protocol/ControlKind";
  import type { Layout } from "./protocol/Layout";
  import type { Link } from "./protocol/Link";
  import type { Attribute } from "./protocol/Attribute";
  import {
    ROWS,
    addControl,
    chooseLayout,
    chosenLayout,
    editMessage,
    emptyCells,
    faderMessage,
    linkControl,
    linkMissing,
    moveControl,
    pressMessage,
    releaseMessage,
    removeControl,
    resizeControl,
    visiblePages,
    pageTabs,
    phoneGrid,
    type Change,
  } from "./lib/controlpages";
  import { columnChoices, setColumns } from "./lib/layouts";
  import { levelOf, setMessage } from "./lib/show";
  import { selectGroup } from "./lib/groups";
  import { paletteButtons, paletteMessage } from "./lib/palettes";
  import { chainOf, mapColumnOfLink } from "./lib/chains";
  import { cellOf, columnsOf, launchable } from "./lib/session";
  import ChainView from "./ChainView.svelte";
  import Panel from "./screens/Panel.svelte";

  let {
    show,
    selection,
    send,
    width,
    height,
    phone = false,
  }: {
    show: State;
    selection: number[];
    send: (message: ClientMessage) => void;
    width: number;
    height: number;
    /** The phone layout: controls in 4 columns in page order (FR-504). */
    phone?: boolean;
  } = $props();

  const ATTRIBUTES: Attribute[] = [
    "Intensity",
    "Red",
    "Green",
    "Blue",
    "White",
    "Zoom",
    "Focus",
    "Iris",
  ];
  const KINDS: { kind: ControlKind; label: string }[] = [
    { kind: "Button", label: "Button" },
    { kind: "Fader", label: "Fader" },
    { kind: "ColourPicker", label: "Colour picker" },
    { kind: "PositionPad", label: "Position pad" },
  ];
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
  let adding: { x: number; y: number } | undefined = $state();
  let error = $state("");
  // Positions of faders linked to scenes; the server keeps no fader positions.
  let sceneLevels: Record<string, number> = $state({});
  // Positions of the crossfaders moved on this device, by number (FR-116).
  let crossfaderLevels: Record<number, number> = $state({});

  // The next scene of a crossfader; picking one starts its travel at 0.
  // @req FR-116
  function pickNext(control: Control, event: Event) {
    if (control.link?.type !== "Crossfader") return;
    const number = control.link.number;
    const value = (event.target as HTMLSelectElement).value;
    crossfaderLevels[number] = 0;
    send({ type: "SetNextScene", crossfader: number, scene: value === "" ? null : value });
  }

  // The next scene of the crossfader a control is linked to, or "".
  function nextOf(control: Control): string {
    const link = control.link;
    if (link?.type !== "Crossfader") return "";
    return show.crossfaders?.find((c) => c.number === link.number)?.next ?? "";
  }

  const current = $derived(layout ? Math.min(page, Math.max(layout.pages.length - 1, 0)) : 0);
  const shown = $derived(layout ? visiblePages(layout, current, width, height) : []);
  const shownPages = $derived(
    layout ? shown.flatMap((i) => (layout.pages[i] ? [{ index: i, p: layout.pages[i] }] : [])) : [],
  );
  // @req FR-504: on the phone, controls in 4 columns in page order while not editing.
  const compact = $derived(phone && !editing);
  function placedOf(controls: Control[]): Control[] {
    return compact ? phoneGrid(controls) : controls;
  }
  function rowsOf(controls: Control[]): number {
    return compact ? Math.max(2, ...placedOf(controls).map((c) => c.y + c.h - 1)) : ROWS;
  }
  const sel = $derived(selected ?? -1);
  const selectedControl = $derived(
    layout && selected !== undefined ? layout.pages[current]?.controls[selected] : undefined,
  );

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

  function newLayout() {
    const name = uniqueName(
      "Phone",
      show.layouts.map((l) => l.name),
    );
    send({
      type: "SetLayout",
      layout: { name, columns: 4, pages: [{ name: "Page 1", controls: [] }] },
    });
    choose(name);
    editing = true;
  }

  // @req FR-039, FR-041
  function apply(change: Change) {
    error = change.error ?? "";
    const message = editMessage(editing, change);
    if (message) send(message);
  }

  function addPage() {
    if (!layout) return;
    const name = uniqueName(
      `Page ${layout.pages.length + 1}`,
      layout.pages.map((p) => p.name),
    );
    apply({ layout: { ...layout, pages: [...layout.pages, { name, controls: [] }] }, error: null });
    page = layout.pages.length;
  }

  function removePage() {
    if (!layout || layout.pages.length < 2) return;
    apply({
      layout: { ...layout, pages: layout.pages.filter((_, i) => i !== current) },
      error: null,
    });
    page = Math.max(current - 1, 0);
    selected = undefined;
  }

  // @req FR-131, FR-140
  function columns(event: Event) {
    if (!layout) return;
    const { layout: next, notFitting } = setColumns(
      layout,
      Number((event.target as HTMLSelectElement).value),
    );
    if (notFitting.length > 0) {
      error = `Fewer columns do not fit: ${notFitting.join(", ")}. Move or shrink them first.`;
      return;
    }
    apply({ layout: next, error: null });
  }

  function add(kind: ControlKind) {
    if (!layout || !adding) return;
    const change = addControl(layout, current, kind, adding.x, adding.y);
    apply(change);
    if (!change.error) selected = change.layout.pages[current]!.controls.length - 1;
    adding = undefined;
  }

  // A link as the value of an option, with its fields in a fixed order.
  function linkValue(link: Link | null): string {
    if (!link) return "";
    switch (link.type) {
      case "Scene":
      case "Animation":
        return JSON.stringify([link.type, link.name]);
      case "Attribute":
        return JSON.stringify([link.type, link.attribute, link.group ?? null]);
      case "Palette":
        return JSON.stringify([link.type, link.palette, link.group ?? null]);
      case "Crossfader":
        return JSON.stringify([link.type, link.number]);
      case "Clip":
        return JSON.stringify([link.type, link.column, link.scene]);
      case "Row":
        return JSON.stringify([link.type, link.scene]);
      case "StopColumn":
        return JSON.stringify([link.type, link.column]);
      case "Macro":
        return JSON.stringify([link.type, link.column, link.name]);
      case "Flash":
        return link.target.type === "Scene"
          ? JSON.stringify([link.type, "Scene", link.target.name])
          : JSON.stringify([link.type, "Fixtures", link.target.fixtures]);
      default:
        return JSON.stringify([link.type]);
    }
  }

  // @req FR-206, FR-207
  function parseLink(value: string): Link | null {
    if (value === "") return null;
    const [type, name, group] = JSON.parse(value) as [string, string?, unknown?];
    const inGroup = typeof group === "string" ? { group } : {};
    if (type === "Blackout" || type === "Freeze") return { type };
    if (type === "Scene") return { type: "Scene", name: name! };
    // @req FR-458
    if (type === "Clip") return { type: "Clip", column: name!, scene: group as string };
    if (type === "Row") return { type: "Row", scene: name! };
    if (type === "StopColumn") return { type: "StopColumn", column: name! };
    if (type === "Macro") return { type: "Macro", column: name!, name: group as string };
    // @req FR-116
    if (type === "Crossfader") return { type: "Crossfader", number: Number(name) };
    if (type === "Attribute") {
      return { type: "Attribute", attribute: name as Attribute, ...inGroup };
    }
    // @req FR-059
    if (type === "Palette") return { type: "Palette", palette: name!, ...inGroup };
    if (type === "Flash" && name === "Scene") {
      return { type: "Flash", target: { type: "Scene", name: group as string } };
    }
    if (type === "Flash" && name === "Fixtures") {
      return { type: "Flash", target: { type: "Fixtures", fixtures: group as number[] } };
    }
    return null;
  }

  // The link value that flashes the selected fixtures.
  const flashSelection = $derived(
    linkValue({ type: "Flash", target: { type: "Fixtures", fixtures: selection } }),
  );

  function label(control: Control): string {
    const link = control.link;
    if (!link) return control.name;
    if (link.type === "Scene" || link.type === "Animation") return link.name;
    // @req FR-054
    if (link.type === "Attribute") {
      return link.group === undefined ? link.attribute : `${link.attribute} · ${link.group}`;
    }
    if (link.type === "Palette") {
      return link.group === undefined ? link.palette : `${link.palette} · ${link.group}`;
    }
    if (link.type === "Crossfader") return `Crossfader ${link.number}`;
    if (link.type === "Clip") return `${link.scene} · ${link.column}`;
    if (link.type === "Row") return `Row ${link.scene}`;
    if (link.type === "StopColumn") return `Stop ${link.column}`;
    if (link.type === "Macro") return `${link.name} · ${link.column}`;
    if (link.type === "Flash") {
      const target = link.target;
      return target.type === "Scene"
        ? `Flash ${target.name}`
        : `Flash ${target.fixtures.length} fixture${target.fixtures.length === 1 ? "" : "s"}`;
    }
    return link.type;
  }

  // The colours of the palette a control is linked to.
  function paletteOf(control: Control) {
    const link = control.link;
    if (link?.type !== "Palette") return [];
    const palette = show.palettes.find((p) => p.name === link.palette);
    return palette ? paletteButtons(palette) : [];
  }

  // @req FR-058, FR-059
  function touchColour(control: Control, colour: string) {
    if (editing) return;
    const message = paletteMessage(control, colour, selection);
    if (message) send(message);
  }

  // Edit mode starts only by holding the lock (ADR-0022, FR-041).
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
    adding = undefined;
    error = "";
  }

  function press(control: Control) {
    if (editing || control.link?.type === "Flash") return;
    const message = pressMessage(control, show);
    if (message) send(message);
  }

  // The column whose chain Map shows in place (FR-489).
  let mapping: string | undefined = $state();

  // Flash buttons held on this device, by control name (FR-206 to FR-208).
  let held: string[] = $state([]);

  // @req FR-206, FR-207
  function hold(control: Control) {
    if (editing || control.link?.type !== "Flash" || held.includes(control.name)) return;
    const message = pressMessage(control, show);
    if (!message) return;
    held = [...held, control.name];
    send(message);
  }

  // @req FR-208
  function letGo(control: Control) {
    if (!held.includes(control.name)) return;
    held = held.filter((name) => name !== control.name);
    const message = releaseMessage(control, show);
    if (message) send(message);
  }

  function holdPointer(control: Control, event: PointerEvent) {
    if (control.link?.type !== "Flash") return;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    hold(control);
  }

  function holdKey(control: Control, event: KeyboardEvent) {
    if ((event.key === " " || event.key === "Enter") && !event.repeat) hold(control);
  }

  function letGoKey(control: Control, event: KeyboardEvent) {
    if (event.key === " " || event.key === "Enter") letGo(control);
  }

  function faderLevel(control: Control): number {
    const link = control.link;
    if (link?.type === "Scene") return sceneLevels[link.name] ?? 0;
    if (link?.type === "Crossfader") return crossfaderLevels[link.number] ?? 0;
    if (link?.type === "Attribute") {
      const fixtures = link.group === undefined ? selection : selectGroup(show.groups, link.group);
      return levelOf(show, fixtures, link.attribute);
    }
    return 0;
  }

  function fade(control: Control, event: Event) {
    if (editing) return;
    const level = Number((event.target as HTMLInputElement).value);
    if (control.link?.type === "Scene") sceneLevels[control.link.name] = level;
    if (control.link?.type === "Crossfader") crossfaderLevels[control.link.number] = level;
    const message = faderMessage(control, show, selection, level);
    if (message) send(message);
  }

  function colour(event: Event) {
    if (editing) return;
    const hex = (event.target as HTMLInputElement).value;
    const parts: [Attribute, number][] = [
      ["Red", parseInt(hex.slice(1, 3), 16)],
      ["Green", parseInt(hex.slice(3, 5), 16)],
      ["Blue", parseInt(hex.slice(5, 7), 16)],
    ];
    for (const [attribute, value] of parts) {
      send(setMessage(selection, attribute, Math.round((value / 255) * 100)));
    }
  }

  function tap(control: Control, index: number) {
    if (editing) {
      selected = index;
      adding = undefined;
    } else if (control.kind === "Button") {
      press(control);
    }
  }
</script>

{#if show.layouts.length === 0}
  <section class="empty">
    <h2>Control pages</h2>
    <p>No layout yet. A layout holds pages of buttons, faders and pickers.</p>
    <button type="button" class="primary" onclick={newLayout}>Create a layout</button>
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
    <!-- @req FR-505 -->
    <div class="tabs" role="tablist">
      {#each pageTabs(layout) as { index: i, name } (name)}
        <button
          type="button"
          role="tab"
          aria-selected={shown.includes(i)}
          onclick={() => {
            page = i;
            selected = undefined;
          }}
        >
          {name}
        </button>
      {/each}
      {#if editing}
        <button type="button" onclick={addPage} aria-label="Add a page">+</button>
      {/if}
    </div>
    {#if !editing}
      <!-- @req FR-041 -->
      <button
        type="button"
        class="lock"
        aria-label="Hold to edit this layout"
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
    <div class="editbar" role="status">
      <span>Editing “{layout.name}”: changes are saved at once</span>
      <button type="button" onclick={stopEditing}>Done</button>
    </div>
    <div class="toolbar layout-tools">
      <label>
        Columns
        <select value={layout.columns} onchange={columns}>
          {#each columnChoices() as c (c)}
            <option value={c}>{c}</option>
          {/each}
        </select>
      </label>
      <button type="button" onclick={removePage} disabled={layout.pages.length < 2}>
        Remove page
      </button>
      <button type="button" onclick={newLayout}>New layout</button>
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
  {/if}

  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  <div class="pages">
    {#each shownPages as { index, p } (index)}
      <!-- @req FR-504 -->
      <div
        class={["grid", { compact }]}
        style:grid-template-columns={`repeat(${compact ? 4 : layout.columns}, minmax(0, 1fr))`}
        style:grid-template-rows={`repeat(${rowsOf(p.controls)}, minmax(var(--cell-h), 1fr))`}
      >
        {#if editing && index === current}
          {#each emptyCells(layout, index) as cell (`${cell.x}:${cell.y}`)}
            <button
              type="button"
              class={["cell", { chosen: adding?.x === cell.x && adding?.y === cell.y }]}
              style:grid-column={`${cell.x} / span 1`}
              style:grid-row={`${cell.y} / span 1`}
              aria-label={`Add a control at column ${cell.x}, row ${cell.y}`}
              onclick={() => {
                adding = cell;
                selected = undefined;
              }}
            >
              +
            </button>
          {/each}
        {/if}
        {#each placedOf(p.controls) as control, i (control.name)}
          <div
            class={[
              "control",
              control.kind,
              {
                missing: linkMissing(control, show),
                selected: editing && index === current && selected === i,
              },
            ]}
            style:grid-column={`${control.x} / span ${control.w}`}
            style:grid-row={`${control.y} / span ${control.h}`}
          >
            {#if editing}
              <button
                type="button"
                class="pick"
                disabled={index !== current}
                onclick={() => tap(control, i)}
              >
                <strong>{label(control)}</strong>
                <small>{control.w} × {control.h}</small>
              </button>
            {:else if control.kind === "Button" && control.link?.type === "Palette"}
              <!-- @req FR-059 -->
              <div class="swatches" role="group" aria-label={label(control)}>
                {#each paletteOf(control) as c (c.name)}
                  <button
                    type="button"
                    class="swatch"
                    style:--swatch={c.css}
                    title={c.name}
                    onclick={() => touchColour(control, c.name)}
                  >
                    <span class="chip" aria-hidden="true"></span>{c.name}
                  </button>
                {:else}
                  <small>{label(control)}: no colours</small>
                {/each}
              </div>
            {:else if control.kind === "Button"}
              <!-- @req FR-040 -->
              <button
                type="button"
                class={[
                  "press",
                  {
                    active:
                      (control.link?.type === "Blackout" && show.blackout) ||
                      (control.link?.type === "Freeze" && show.frozen) ||
                      held.includes(control.name),
                  },
                ]}
                onclick={() => press(control)}
                onpointerdown={(e) => holdPointer(control, e)}
                onpointerup={() => letGo(control)}
                onpointercancel={() => letGo(control)}
                onlostpointercapture={() => letGo(control)}
                onkeydown={(e) => holdKey(control, e)}
                onkeyup={(e) => letGoKey(control, e)}
                onblur={() => letGo(control)}
                aria-disabled={linkMissing(control, show) || !control.link}
              >
                {label(control)}
                {#if linkMissing(control, show)}<small>
                    Scene missing
                  </small>{:else if !control.link}<small> Not linked </small>{/if}
              </button>
            {:else if control.kind === "Fader"}
              <label class="fader">
                <span>{label(control)}</span>
                <input
                  type="range"
                  min="0"
                  max="100"
                  step="1"
                  value={faderLevel(control)}
                  disabled={linkMissing(control, show) || !control.link}
                  oninput={(e) => fade(control, e)}
                />
                <output>
                  {linkMissing(control, show)
                    ? "Scene missing"
                    : `${Math.round(faderLevel(control))} %`}
                </output>
                {#if control.link?.type === "Crossfader"}
                  <select
                    aria-label="Next scene"
                    value={nextOf(control)}
                    disabled={editing}
                    onchange={(e) => pickNext(control, e)}
                  >
                    <option value="">next scene …</option>
                    {#each show.scenes as s (s.name)}
                      <option value={s.name}>{s.name}</option>
                    {/each}
                  </select>
                {/if}
              </label>
            {:else if control.kind === "ColourPicker"}
              <label class="colour">
                <span>{control.name}</span>
                <input type="color" disabled={selection.length === 0} oninput={colour} />
                <small>
                  {selection.length === 0 ? "Select fixtures first" : "Selected fixtures"}
                </small>
              </label>
            {:else}
              <div class="pad">
                <span>{control.name}</span>
                <small>Pan and tilt come with aiming moving heads</small>
              </div>
            {/if}
          </div>
        {/each}
      </div>
    {/each}
  </div>

  {#if editing && adding}
    <div class="dock" role="region" aria-label="Add a control">
      <strong>Add at column {adding.x}, row {adding.y}</strong>
      <div class="actions">
        {#each KINDS as k (k.kind)}
          <button type="button" onclick={() => add(k.kind)}>{k.label}</button>
        {/each}
        <button type="button" onclick={() => (adding = undefined)}>Cancel</button>
      </div>
    </div>
  {:else if editing && selectedControl && selected !== undefined}
    <!-- @req FR-039, FR-040 -->
    <div class="dock" role="region" aria-label="Selected control">
      <strong>{label(selectedControl)}</strong>
      {#if selectedControl.kind === "Button" || selectedControl.kind === "Fader"}
        <label>
          Link
          <select
            value={linkValue(selectedControl.link)}
            onchange={(e) =>
              apply(
                linkControl(
                  layout!,
                  current,
                  sel,
                  parseLink((e.target as HTMLSelectElement).value),
                ),
              )}
          >
            <option value="">not linked</option>
            {#each show.scenes as s (s.name)}
              <option value={linkValue({ type: "Scene", name: s.name })}>Scene {s.name}</option>
            {/each}
            {#if selectedControl.kind === "Fader"}
              <!-- @req FR-116 -->
              {#each [1, 2, 3, 4] as n (n)}
                <option value={linkValue({ type: "Crossfader", number: n })}>Crossfader {n}</option>
              {/each}
              {#each ATTRIBUTES as a (a)}
                <option value={linkValue({ type: "Attribute", attribute: a })}>
                  {a} of the selection
                </option>
              {/each}
              <!-- @req FR-458 -->
              {#each columnsOf(show) as c (c.name)}
                {#each chainOf(show, c.name).macros as m (m.name)}
                  <option value={linkValue({ type: "Macro", column: c.name, name: m.name })}>
                    Macro {m.name} of {c.name}
                  </option>
                {/each}
              {/each}
              <!-- @req FR-054 -->
              {#each show.groups as g (g.name)}
                {#each ATTRIBUTES as a (a)}
                  <option value={linkValue({ type: "Attribute", attribute: a, group: g.name })}>
                    {a} of group {g.name}
                  </option>
                {/each}
              {/each}
            {:else}
              <option value={linkValue({ type: "Blackout" })}>Blackout</option>
              <option value={linkValue({ type: "Freeze" })}>Freeze</option>
              <!-- @req FR-458 -->
              {#each show.scenes as s (s.name)}
                <option value={linkValue({ type: "Row", scene: s.name })}>
                  Launch row {s.name}
                </option>
                {#each columnsOf(show) as c (c.name)}
                  {#if launchable(cellOf(show, s, c))}
                    <option value={linkValue({ type: "Clip", column: c.name, scene: s.name })}>
                      Launch {s.name} in {c.name}
                    </option>
                  {/if}
                {/each}
              {/each}
              {#each columnsOf(show) as c (c.name)}
                <option value={linkValue({ type: "StopColumn", column: c.name })}>
                  Stop {c.name}
                </option>
              {/each}
              <!-- @req FR-059 -->
              {#each show.palettes as pal (pal.name)}
                <option value={linkValue({ type: "Palette", palette: pal.name })}>
                  Palette {pal.name} for the selection
                </option>
                {#each show.groups as g (g.name)}
                  <option value={linkValue({ type: "Palette", palette: pal.name, group: g.name })}>
                    Palette {pal.name} for group {g.name}
                  </option>
                {/each}
              {/each}
              <!-- @req FR-206, FR-207 -->
              {#each show.scenes as s (s.name)}
                <option
                  value={linkValue({ type: "Flash", target: { type: "Scene", name: s.name } })}
                >
                  Flash scene {s.name}
                </option>
              {/each}
              {#if selectedControl.link?.type === "Flash" && selectedControl.link.target.type === "Fixtures" && linkValue(selectedControl.link) !== flashSelection}
                <option value={linkValue(selectedControl.link)}>
                  {label(selectedControl)} (as set)
                </option>
              {/if}
              <option value={flashSelection} disabled={selection.length === 0}>
                Flash the {selection.length} selected fixture{selection.length === 1 ? "" : "s"}
              </option>
            {/if}
          </select>
        </label>
        {#if mapColumnOfLink(selectedControl.link)}
          <!-- @req FR-489 -->
          <button type="button" onclick={() => (mapping = mapColumnOfLink(selectedControl.link))}>
            Map
          </button>
        {/if}
      {/if}
      <div class="steppers">
        <span>Move</span>
        <button
          type="button"
          aria-label="Move left"
          onclick={() => apply(moveControl(layout!, current, sel, -1, 0))}
        >
          ←
        </button>
        <button
          type="button"
          aria-label="Move up"
          onclick={() => apply(moveControl(layout!, current, sel, 0, -1))}
        >
          ↑
        </button>
        <button
          type="button"
          aria-label="Move down"
          onclick={() => apply(moveControl(layout!, current, sel, 0, 1))}
        >
          ↓
        </button>
        <button
          type="button"
          aria-label="Move right"
          onclick={() => apply(moveControl(layout!, current, sel, 1, 0))}
        >
          →
        </button>
      </div>
      <div class="steppers">
        <span>Width {selectedControl.w}</span>
        <button
          type="button"
          aria-label="Narrower"
          onclick={() => apply(resizeControl(layout!, current, sel, -1, 0))}
        >
          −
        </button>
        <button
          type="button"
          aria-label="Wider"
          onclick={() => apply(resizeControl(layout!, current, sel, 1, 0))}
        >
          +
        </button>
        <span>Height {selectedControl.h}</span>
        <button
          type="button"
          aria-label="Lower"
          onclick={() => apply(resizeControl(layout!, current, sel, 0, -1))}
        >
          −
        </button>
        <button
          type="button"
          aria-label="Taller"
          onclick={() => apply(resizeControl(layout!, current, sel, 0, 1))}
        >
          +
        </button>
      </div>
      <div class="actions">
        <button
          type="button"
          class="danger"
          onclick={() => {
            apply(removeControl(layout!, current, sel));
            selected = undefined;
          }}
        >
          Remove
        </button>
        <button type="button" onclick={() => (selected = undefined)}>Close</button>
      </div>
    </div>
  {/if}
{/if}

{#if mapping}
  <!-- @req FR-489 -->
  <Panel
    title="Chain of {mapping}"
    mode={phone ? "sheet" : "drawer"}
    onclose={() => (mapping = undefined)}
  >
    <ChainView {show} {send} column={mapping} compact />
  </Panel>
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
  .tabs button {
    background: transparent;
    border-color: transparent;
    color: var(--muted);
  }
  .tabs button[aria-selected="true"] {
    background: var(--accent-bg);
    border-color: var(--accent);
    color: var(--accent);
  }
  .lock {
    min-width: var(--control-h);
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
    margin: 0 calc(-1 * var(--pad)) 10px;
    padding: 4px var(--pad);
    background: var(--accent);
    color: var(--accent-ink);
    font-weight: 600;
    font-size: var(--fs-small);
  }
  .editbar button {
    background: var(--accent-ink);
    color: var(--accent);
    border-color: var(--accent-ink);
  }
  .layout-tools {
    margin-bottom: 10px;
  }
  .error {
    margin-bottom: 10px;
  }
  .pages {
    display: flex;
    gap: var(--pad);
  }
  .grid {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 4px;
  }
  .cell {
    height: 100%;
    border: 1px dashed var(--line-strong);
    background: transparent;
    color: var(--muted);
  }
  .cell.chosen {
    border-color: var(--accent);
    color: var(--accent);
  }
  .control {
    min-width: 0;
    display: flex;
  }
  .control > * {
    flex: 1;
    min-width: 0;
  }
  .control.selected .pick {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  .pick,
  .press {
    height: 100%;
    flex-direction: column;
    gap: 2px;
    padding: 4px;
    background: var(--surface);
    border: 1px solid var(--line);
    font-weight: 600;
    white-space: normal;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    height: 100%;
    overflow: auto;
    align-content: flex-start;
  }
  .swatch {
    flex: 1 1 4rem;
    gap: 4px;
    padding: 0 6px;
    background: var(--surface);
    border: 1px solid var(--line);
    font-size: var(--fs-small);
  }
  .chip {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    border: 1px solid var(--line);
    background: var(--swatch);
    flex: none;
  }
  .press.active {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-ink);
  }
  .press.active small {
    color: var(--accent-ink);
  }
  .missing .press,
  .missing .fader {
    border-style: dashed;
    border-color: var(--danger-line);
    color: var(--danger);
  }
  small {
    font-size: var(--fs-label);
    font-weight: 400;
  }
  .fader,
  .colour,
  .pad {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
    padding: 4px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    font-size: var(--fs-small);
    font-weight: 600;
    letter-spacing: normal;
    text-transform: none;
    text-align: center;
    color: var(--text);
  }
  .fader output {
    font-size: var(--fs-label);
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }
  .fader input {
    flex: 1;
    writing-mode: vertical-lr;
    direction: rtl;
    height: auto;
    min-height: 0;
    width: var(--control-h);
  }
  .colour input {
    flex: 1;
    width: 100%;
    height: auto;
    min-height: var(--control-h);
    padding: 0;
    border: 0;
  }
  .dock {
    position: sticky;
    bottom: calc(-1 * var(--pad));
    margin: var(--pad) calc(-1 * var(--pad)) calc(-1 * var(--pad));
    padding: 10px var(--pad) var(--pad);
    background: var(--surface);
    border-top: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .dock label {
    align-self: flex-start;
  }
  .steppers {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--gap);
  }
  .actions {
    justify-content: flex-start;
  }
  .steppers span {
    font-size: var(--fs-label);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--muted);
    min-width: 4.5rem;
  }
  .steppers button {
    min-width: var(--control-h);
    padding: 0;
  }
  @media (pointer: coarse) {
    .fader input {
      width: var(--touch);
    }
  }
</style>
