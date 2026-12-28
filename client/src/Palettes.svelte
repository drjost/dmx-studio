<script module lang="ts">
  // What the operator chose last on this device, kept while the panel is closed.
  const last: { group: string | null; colour: string | undefined } = {
    group: null,
    colour: undefined,
  };
</script>

<script lang="ts">
  // The Palettes panel on Live (prototype docs/prototypes/palettes): Apply
  // switches the master palette and applies colour names; Edit changes the
  // palettes in place, without pop-ups. On a phone only Apply is offered.
  import { tick, untrack } from "svelte";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { Palette } from "./protocol/Palette";
  import type { Rgb } from "./protocol/Rgb";
  import type { State } from "./protocol/State";
  import ColourEditor from "./components/ColourEditor.svelte";
  import Confirm from "./components/Confirm.svelte";
  import {
    DEFAULT_CHANGE,
    addedName,
    applyMessage,
    applyTargets,
    changeLabel,
    changeOf,
    checkName,
    dropIndex,
    footerText,
    gapText,
    missingOf,
    nameRemoval,
    paletteDeletion,
    paletteModes,
    stripOf,
    swatchesOf,
    switchMessage,
    type Deletion,
    type PaletteMode,
    type Swatch,
  } from "./lib/palettes";

  let {
    show,
    selection,
    send,
    phone = false,
    onclose,
  }: {
    show: State;
    selection: number[];
    send: (message: ClientMessage) => void;
    phone?: boolean;
    /** Closes the panel; the phone sheet has its own close button. */
    onclose?: () => void;
  } = $props();

  // @req FR-1477
  let mode: PaletteMode = $state("Use");
  let group: string | null = $state(last.group);
  let applied: string | undefined = $state(last.colour);
  /** The colour in the editor: palette and colour name by position. */
  let edit: { p: number; c: number } | null = $state(null);
  /** Why a typed name was not taken, by field. */
  let errors: Record<string, string> = $state({});
  /** A deletion that waits for its confirmation. */
  let asking: (Deletion & { key: string }) | null = $state(null);
  /** The palette whose deletion waits for its confirmation. */
  let deleting: { question: string; message: ClientMessage } | null = $state(null);
  /** What was asked of the server and is waited for. */
  let waiting: { kind: "palette" | "colour"; before: string[]; p: number } | null = $state(null);
  let root: HTMLElement | undefined = $state();

  const names = $derived(show.colour_names ?? []);
  const change = $derived(show.palette_change ?? DEFAULT_CHANGE);
  const master = $derived(show.palettes.find((p) => p.name === show.master_palette));
  const targets = $derived(applyTargets(show, selection));
  // A group that is gone falls back to the selection.
  const target = $derived(targets.find((t) => t.group === group) ?? targets[0]!);
  const columns = $derived(Math.max(6, names.length));

  // @req FR-944, FR-946: open the editor on a new colour, focus a new palette.
  $effect(() => {
    const now = waiting?.kind === "palette" ? show.palettes.map((p) => p.name) : names;
    untrack(() => {
      if (!waiting) return;
      const added = addedName(waiting.before, now);
      if (added === undefined) return;
      if (waiting.kind === "colour") {
        edit = { p: waiting.p, c: now.indexOf(added) };
      } else {
        const at = now.indexOf(added);
        void tick().then(() => {
          const input = root?.querySelector<HTMLInputElement>(`input[data-palette="${at}"]`);
          input?.focus();
          input?.select();
        });
      }
      waiting = null;
    });
  });

  // @req FR-938
  function pick(name: string) {
    send(switchMessage(name));
  }

  // @req FR-939, FR-936
  function apply(colour: string) {
    const message = applyMessage(target.group, selection, colour);
    if (!message) return;
    send(message);
    applied = last.colour = colour;
  }

  function choose(to: string | null) {
    group = last.group = to;
  }

  // @req FR-934
  function setChange(fade: boolean, seconds = change.fade_ms / 1000) {
    send({ type: "SetPaletteChange", change: changeOf(fade, seconds) });
  }

  // @req FR-940
  function rename(kind: "palette" | "colour", from: string, input: HTMLInputElement, key: string) {
    const taken = kind === "palette" ? show.palettes.map((p) => p.name) : names;
    const { name, error } = checkName(kind, input.value, from, taken);
    errors = error ? { [key]: error } : {};
    if (name === undefined) input.value = from;
    else if (kind === "palette") send({ type: "RenamePalette", from, to: name });
    else send({ type: "RenameColourName", from, to: name });
  }

  // @req FR-946
  function newPalette() {
    waiting = { kind: "palette", before: show.palettes.map((p) => p.name), p: 0 };
    send({ type: "NewPalette" });
  }

  // @req FR-944
  function addColour(palette: Palette, p: number) {
    waiting = { kind: "colour", before: [...names], p };
    send({ type: "AddColourName", palette: palette.name });
  }

  // @req FR-948, FR-953
  function remove(deletion: Deletion, key: string) {
    if (deletion.question) asking = { ...deletion, key };
    else confirm(deletion.message);
  }

  function confirm(message: ClientMessage) {
    asking = null;
    edit = null;
    send(message);
  }

  // @req FR-942
  function recolour(palette: string, colour: string, value: Rgb) {
    send({ type: "SetPaletteColour", palette, colour, value });
  }

  // ---- dragging a colour to another place (FR-943) ----
  let dragged: { p: number; from: number; over: number | null } | null = $state(null);

  function move(name: string, index: number) {
    if (index < 0 || index >= names.length) return;
    edit = null;
    send({ type: "MoveColourName", name, index });
  }

  function grab(event: PointerEvent, p: number, from: number) {
    event.preventDefault();
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    dragged = { p, from, over: from };
  }
  function drag(event: PointerEvent) {
    if (!dragged) return;
    const tiles = root?.querySelectorAll(`[data-tiles="${dragged.p}"] [data-tile]`) ?? [];
    const boxes = [...tiles].map((t) => t.getBoundingClientRect());
    dragged.over = dropIndex(boxes, event.clientX, event.clientY);
  }
  function drop() {
    const done = dragged;
    dragged = null;
    if (done && done.over !== null && done.over !== done.from) {
      move(names[done.from]!, done.over);
    }
  }
  function nudge(event: KeyboardEvent, name: string, from: number) {
    const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -3, ArrowDown: 3 }[event.key];
    if (step === undefined) return;
    event.preventDefault();
    move(name, from + step);
  }

  const startColour = (name: string): Rgb =>
    show.shown_colours?.find((c) => c.name === name)?.colour ?? {
      red: 100,
      green: 100,
      blue: 100,
    };
</script>

{#snippet tile(swatch: Swatch)}
  <span class={["face", { gap: !swatch.css }]} style:background={swatch.css}></span>
  <span class="caption">{swatch.label}</span>
{/snippet}

{#snippet question(key: string)}
  {#if asking?.key === key}
    <div class="ask" role="alertdialog" aria-label="Confirm">
      <p>{asking.question}</p>
      <div>
        <button type="button" class="danger solid" onclick={() => confirm(asking!.message)}>
          Delete anyway
        </button>
        <button type="button" class="tool" onclick={() => (asking = null)}>Cancel</button>
      </div>
    </div>
  {/if}
{/snippet}

<div class={["palettes", { phone }]} bind:this={root}>
  {#if !phone}
    <header>
      <h2>Palettes</h2>
      <div class="segment" role="group" aria-label="Mode">
        {#each paletteModes(phone) as m (m)}
          <button
            type="button"
            aria-pressed={mode === m}
            onclick={() => {
              mode = m;
              edit = null;
              asking = null;
              errors = {};
            }}
          >
            {m}
          </button>
        {/each}
      </div>
      <button type="button" class="close" aria-label="Close palettes" onclick={() => onclose?.()}>
        ×
      </button>
    </header>
  {/if}

  <div class="body">
    {#if mode === "Use"}
      <!-- @req FR-938, FR-935 -->
      <section>
        <div class="line">
          <h3>Master palette</h3>
          {#if !phone}
            <!-- @req FR-934 -->
            {#if change.fade}
              <input
                class="seconds"
                type="number"
                min="0.1"
                max="30"
                step="0.1"
                value={change.fade_ms / 1000}
                aria-label="Fade time in seconds"
                onchange={(e) => setChange(true, Number(e.currentTarget.value))}
              />
            {/if}
            <div class="segment small" role="group" aria-label="Change">
              <button type="button" aria-pressed={!change.fade} onclick={() => setChange(false)}>
                Cut
              </button>
              <button type="button" aria-pressed={change.fade} onclick={() => setChange(true)}>
                {changeLabel({ ...change, fade: true })}
              </button>
            </div>
          {/if}
        </div>
        {#if show.palettes.length === 0}
          <p class="empty">
            No palettes yet. {phone ? "Make one on a tablet or computer." : "Make one in Edit."}
          </p>
        {/if}
        {#each show.palettes as palette (palette.name)}
          {const active = $derived(palette.name === show.master_palette)}
          {const gap = $derived(gapText(missingOf(show, palette.name)))}
          <button
            type="button"
            class={["master", { active }]}
            aria-label={`Make ${palette.name} the master palette`}
            aria-pressed={active}
            onclick={() => pick(palette.name)}
          >
            <span class="title">
              <span class="name">{palette.name}</span>
              {#if active && !phone}<span class="badge">Active</span>{/if}
            </span>
            <span class="strip" style:--columns={columns}>
              {#each stripOf(show, palette) as css, i (i)}
                <span class={["bar", { gap: !css }]} style:background={css}></span>
              {/each}
            </span>
            {#if gap && !phone}<span class="missing">{gap}</span>{/if}
          </button>
        {/each}
      </section>

      <!-- @req FR-939 -->
      <section>
        <h3>Colour goes to</h3>
        <div class="chips" role="group" aria-label="Colour goes to">
          {#each targets as t (t.group ?? "")}
            <button
              type="button"
              class="chip"
              aria-pressed={t.group === target.group}
              onclick={() => choose(t.group)}
            >
              {t.label}
            </button>
          {/each}
        </div>
      </section>

      {#if master}
        <section>
          {#if !phone}<h3>Colours of {master.name}</h3>{/if}
          {#if target.count === 0}
            <p class="empty">Select fixtures or pick a group.</p>
          {/if}
          <div class="grid">
            {#each swatchesOf(show, master) as swatch (swatch.name)}
              <button
                type="button"
                class={["swatch", { applied: applied === swatch.name, gap: !swatch.css }]}
                aria-label={`Set ${swatch.name}`}
                aria-pressed={applied === swatch.name}
                disabled={target.count === 0}
                onclick={() => apply(swatch.name)}
              >
                {@render tile(swatch)}
                {#if applied === swatch.name}<span class="check" aria-hidden="true">✓</span>{/if}
              </button>
            {/each}
          </div>
        </section>
      {/if}
    {:else}
      {#each show.palettes as palette, p (p)}
        <section>
          <div class="line">
            <input
              class="title"
              data-palette={p}
              aria-label="Name of the palette"
              value={palette.name}
              onchange={(e) => rename("palette", palette.name, e.currentTarget, `p${p}`)}
              onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()}
            />
            <!-- @req FR-947 -->
            <button
              type="button"
              class="tool"
              onclick={() => send({ type: "DuplicatePalette", name: palette.name })}
            >
              Duplicate
            </button>
            <button
              type="button"
              class="tool danger"
              onclick={() => {
                const { question, message } = paletteDeletion(show, palette.name);
                asking = null;
                deleting = {
                  question: question ?? `Delete the palette “${palette.name}”?`,
                  message,
                };
              }}
            >
              Delete
            </button>
          </div>
          {#if errors[`p${p}`]}<p class="problem" role="alert">{errors[`p${p}`]}</p>{/if}
          <div class="grid" data-tiles={p}>
            {#each swatchesOf(show, palette) as swatch, c (swatch.name)}
              <div
                class={[
                  "holder",
                  {
                    over: dragged?.p === p && dragged.over === c && dragged.from !== c,
                    dragging: dragged?.p === p && dragged.from === c,
                  },
                ]}
                data-tile
              >
                <button
                  type="button"
                  class={["swatch", { editing: edit?.p === p && edit.c === c, gap: !swatch.css }]}
                  aria-label={`Edit ${swatch.name} of ${palette.name}`}
                  onclick={() => {
                    edit = { p, c };
                    asking = null;
                    errors = {};
                  }}
                >
                  {@render tile(swatch)}
                </button>
                {#if swatch.css}
                  <!-- @req FR-943 -->
                  <button
                    type="button"
                    class="handle"
                    aria-label={`Move ${swatch.name}`}
                    onpointerdown={(e) => grab(e, p, c)}
                    onpointermove={drag}
                    onpointerup={drop}
                    onpointercancel={() => (dragged = null)}
                    onkeydown={(e) => nudge(e, swatch.name, c)}
                  >
                    ⋮⋮
                  </button>
                {/if}
              </div>
            {/each}
            <button type="button" class="add" onclick={() => addColour(palette, p)}>
              + Colour
            </button>
          </div>
          {#if edit?.p === p && names[edit.c] !== undefined}
            {const name = $derived(names[edit.c]!)}
            {#key `${p}-${edit.c}`}
              <ColourEditor
                {name}
                colour={palette.colours.find((c) => c.name === name)?.colour ?? null}
                start={startColour(name)}
                error={errors.colour ?? ""}
                onrgb={(value) => recolour(palette.name, name, value)}
                onrename={(input) => rename("colour", name, input, "colour")}
                ondone={() => (edit = null)}
                ondelete={/* @req FR-945 */ () =>
                  send({ type: "RemovePaletteColour", palette: palette.name, colour: name })}
                onremove={() => remove(nameRemoval(show, name), "colour")}
              />
            {/key}
            {@render question("colour")}
          {/if}
        </section>
      {/each}
      <button type="button" class="add wide" onclick={newPalette}>
        + New palette{master ? ` (copies the colour names of ${master.name})` : ""}
      </button>
    {/if}
    {#if phone}
      <p class="foot-note">{footerText(mode, change, true)}</p>
    {/if}
  </div>

  {#if !phone}
    <footer>{footerText(mode, change, false, names[0])}</footer>
  {/if}
</div>

<!-- @req FR-1485 -->
{#if deleting}
  <Confirm
    question={deleting.question}
    action="Delete palette"
    danger
    onyes={() => {
      confirm(deleting!.message);
      deleting = null;
    }}
    onno={() => (deleting = null)}
  />
{/if}

<style>
  .palettes {
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
  }
  header {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 14px 16px;
    border-bottom: 1px solid var(--line);
  }
  h2 {
    flex: 1;
    margin: 0;
    font-size: 17px;
    font-weight: 600;
  }
  .close {
    width: 36px;
    min-height: 36px;
    padding: 0;
    border-color: var(--line);
    background: transparent;
    color: var(--muted);
    font-size: 18px;
  }
  .segment {
    display: flex;
    padding: 3px;
    background: var(--surface-deep);
    border: 1px solid var(--line);
    border-radius: 8px;
  }
  .segment button {
    min-height: 30px;
    padding: 0 14px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: var(--muted);
    font-weight: 400;
  }
  .segment button[aria-pressed="true"] {
    background: var(--accent-bg);
    color: var(--accent-bright);
    font-weight: 600;
  }
  .segment.small {
    padding: 2px;
    border-radius: 6px;
  }
  .segment.small button {
    min-height: 26px;
    padding: 0 10px;
    font-size: var(--fs-small);
  }
  .seconds {
    width: 64px;
    height: 30px;
    font-size: var(--fs-small);
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding: 14px 16px;
  }
  .phone .body {
    padding: 0;
    gap: 14px;
    overflow: visible;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  h3 {
    flex: 1;
    margin: 0;
    font-size: var(--fs-label);
    font-weight: 400;
    color: var(--faint);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }
  .master {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
    padding: 10px 12px;
    background: var(--surface-deep);
    border: 1px solid var(--line);
    text-align: left;
    white-space: normal;
  }
  .master.active {
    padding: 9px 11px;
    border: 2px solid var(--accent);
  }
  .title {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  span.title .name {
    flex: 1;
    min-width: 0;
    font-size: 14px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .badge {
    padding: 2px 8px;
    border-radius: 10px;
    background: var(--accent-text);
    color: var(--accent-ink);
    font-size: 11px;
  }
  .strip {
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    gap: 3px;
  }
  .bar {
    height: 18px;
    border-radius: 3px;
  }
  .bar.gap {
    border: 1px dashed var(--warn-line);
  }
  .missing {
    font-size: var(--fs-small);
    font-weight: 400;
    color: var(--warn-text);
    padding: 1px 6px;
    border-radius: 5px;
    background: var(--warn-bg);
  }
  .phone .master {
    flex-direction: row;
    align-items: center;
    gap: 10px;
    min-height: 48px;
    padding: 8px 10px;
  }
  .phone .master .title {
    width: 96px;
    flex: none;
  }
  .phone .strip {
    flex: 1;
  }
  .phone .bar {
    height: 22px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    min-height: 36px;
    border-color: var(--line-strong);
    border-radius: 18px;
    padding: 0 12px;
    background: transparent;
    color: var(--label);
  }
  .chip[aria-pressed="true"] {
    border-color: var(--accent);
    background: var(--accent-bg);
    color: var(--accent-bright);
  }
  .phone .chips {
    flex-wrap: nowrap;
    overflow-x: auto;
    margin: 0 -14px;
    padding: 0 14px;
  }
  .phone .chip {
    flex: none;
    min-height: 44px;
    border-radius: 22px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }
  .holder {
    position: relative;
    display: grid;
    border-radius: 8px;
  }
  .holder.over {
    outline: 2px dashed var(--accent);
    outline-offset: 2px;
  }
  .holder.dragging {
    opacity: 0.5;
  }
  .swatch {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 0;
    min-width: 0;
    padding: 4px;
    background: var(--surface-deep);
    border: 2px solid var(--line);
    text-align: left;
  }
  .swatch.gap {
    border: 2px dashed var(--warn-line);
  }
  .swatch.applied {
    border-color: var(--text);
  }
  .swatch.editing {
    border-color: var(--accent);
  }
  .swatch:disabled {
    opacity: 1;
  }
  .face {
    height: 48px;
    border-radius: 5px;
  }
  .face.gap {
    background: repeating-linear-gradient(45deg, var(--surface-3) 0 6px, var(--surface) 6px 12px);
  }
  .caption {
    padding: 5px 2px 1px;
    font-size: var(--fs-small);
    font-weight: 400;
    color: var(--label);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .swatch.gap .caption {
    color: var(--warn-text);
    padding: 1px 6px;
    border-radius: 5px;
    background: var(--warn-bg);
  }
  .check {
    position: absolute;
    top: 10px;
    right: 10px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    border-radius: 10px;
    background: var(--surface-deep);
    font-size: 12px;
  }
  .handle {
    position: absolute;
    top: 6px;
    left: 6px;
    width: 24px;
    min-height: 24px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--accent-ink);
    opacity: 0.7;
    font-size: 14px;
    letter-spacing: -2px;
    touch-action: none;
    cursor: grab;
  }
  .add {
    min-height: 76px;
    border: 1px dashed var(--line-strong);
    background: transparent;
    color: var(--faint);
    font-weight: 400;
  }
  .add.wide {
    flex: none;
    min-height: 44px;
    color: var(--muted);
    white-space: normal;
  }
  input.title {
    flex: 1;
    height: 34px;
    font-size: 15px;
    font-weight: 600;
    border-color: var(--line-strong);
  }
  .tool {
    min-height: 34px;
    padding: 0 10px;
    border-color: var(--line-strong);
    background: transparent;
    color: var(--muted);
    font-weight: 400;
  }
  .tool.danger {
    border-color: var(--danger-line);
    color: var(--danger);
  }
  .ask {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    border: 1px solid var(--danger-line);
    border-radius: 8px;
    background: var(--danger-bg);
  }
  .ask p {
    margin: 0;
  }
  .ask div {
    display: flex;
    gap: 8px;
  }
  .empty,
  .problem {
    margin: 0;
    font-size: var(--fs-small);
  }
  .foot-note {
    margin: 0;
    font-size: var(--fs-small);
    line-height: 1.5;
    color: var(--faint);
  }
  footer {
    padding: 10px 16px;
    border-top: 1px solid var(--line);
    font-size: var(--fs-small);
    line-height: 1.5;
    color: var(--faint);
  }
</style>
