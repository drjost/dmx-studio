<script lang="ts">
  // The properties of the control selected in edit mode (FR-389): label,
  // targets, behaviour, colour and size, and the settings of its kind.
  import type { Attribute } from "../protocol/Attribute";
  import type { Behaviour } from "../protocol/Behaviour";
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { Control } from "../protocol/Control";
  import type { ControlColour } from "../protocol/ControlColour";
  import type { Layout } from "../protocol/Layout";
  import type { Link } from "../protocol/Link";
  import type { MixerMode } from "../protocol/MixerMode";
  import type { State } from "../protocol/State";
  import {
    addPreset,
    attributeChoices,
    behaviourOf,
    behavioursOf,
    deletePreset,
    editRow,
    leftAlone,
    paletteOf,
    presetTable,
    presetsOf,
    renamePreset,
    rowColours,
    setMoveTime,
    storePositions,
    useOwnColours,
    usePalette,
    type RowEdit,
  } from "../lib/controls";
  import {
    COLOURS,
    deleteControl,
    duplicateControl,
    kindInfo,
    labelOf,
    removeTarget,
    resizeControlBy,
    setColour,
    setLabel,
    targetName,
    targetsOf,
    updateControl,
    type Edit,
  } from "../lib/pages";
  import {
    currentLevel,
    fixedAttribute,
    keepSendsFor,
    linkRows,
    sendOf,
    setSend,
    setShape,
    shapeOf,
    type Shape,
  } from "../lib/linking";
  import { cssColour, rgbOf } from "../lib/palettes";
  import TargetPicker from "./TargetPicker.svelte";
  import { chainOf, mapColumnOfLink } from "../lib/chains";
  import { cellOf, columnsOf, launchable } from "../lib/session";
  import ChainView from "../ChainView.svelte";
  import Panel from "../screens/Panel.svelte";

  let {
    layout,
    page,
    index,
    show,
    selection,
    send,
    onedit,
    onclose,
  }: {
    layout: Layout;
    page: number;
    index: number;
    show: State;
    selection: number[];
    send: (message: ClientMessage) => void;
    onedit: (edit: Edit) => void;
    onclose: () => void;
  } = $props();

  const control: Control = $derived(layout.pages[page]!.controls[index]!);
  const targets = $derived(targetsOf(control));
  const behaviour = $derived(behaviourOf(control));
  const behaviours = $derived(behavioursOf(control));
  const choices = $derived(attributeChoices(control, show, selection));
  const alone = $derived(behaviour === "Attribute" ? leftAlone(control, show, selection) : []);
  const MIXER_MODES: MixerMode[] = ["Rgb", "Rgbw", "Rgba", "Rgbaw", "RgbawUv"];
  const COLOUR_NAMES = Object.keys(COLOURS) as ControlColour[];

  const PICKED: Link["type"][] = ["Group", "GroupChannel", "Fixture", "Channel"];
  let picking = $state(false);
  let preset = $state(0);
  const presets = $derived(presetsOf(control));
  const chosen = $derived(Math.min(preset, presets.length - 1));

  function change(next: Control | null) {
    if (next) onedit(updateControl(layout, page, index, next));
  }

  /** The picker sets the groups, fixtures and channels; other targets stay, send amounts stay with their targets (FR-433). */
  // @req FR-410, FR-433
  function applyPicked(links: Link[]) {
    const others = targets.filter((t) => !PICKED.includes(t.type));
    const all = [...others, ...links];
    const kept = keepSendsFor(control, all);
    onedit(
      updateControl(layout, page, index, {
        link: undefined,
        targets: all,
        sends: kept.sends,
      }),
    );
    picking = false;
  }

  /** Writes the shaping and send amounts of a changed control (ADR-0074). */
  function reshape(next: Control) {
    onedit(updateControl(layout, page, index, { shape: next.shape, sends: next.sends }));
  }

  const shape = $derived(shapeOf(control));
  const shapeable = $derived(control.kind === "Fader" || control.kind === "Knob");
  const fixed = $derived(fixedAttribute(control));
  const fixtureCount = $derived(linkRows(control, show, selection, 0).length);
  const rows = $derived(linkRows(control, show, selection, currentLevel(control, show, selection)));
  const amountOf = (t: Link) => (PICKED.includes(t.type) ? sendOf(control, t) : 100);
  const num = (e: Event) => Number((e.target as HTMLInputElement).value);

  // @req FR-406
  function row(edit: RowEdit) {
    const result = editRow(control, edit);
    for (const m of result.messages) send(m);
    change(result.control);
  }
  let newColour = $state("");

  /** Session targets a control can take: launches and stops for buttons, macros for faders (FR-458). */
  // @req FR-458
  const sessionTargets = $derived.by((): { label: string; link: Link }[] => {
    const columns = columnsOf(show);
    if (control.kind === "Button") {
      return [
        ...show.scenes.flatMap((scene) => [
          { label: `Launch row ${scene.name}`, link: { type: "Row", scene: scene.name } as Link },
          ...columns
            .filter((c) => launchable(cellOf(show, scene, c)))
            .map((c) => ({
              label: `Launch ${scene.name} in ${c.name}`,
              link: { type: "Clip", column: c.name, scene: scene.name } as Link,
            })),
        ]),
        ...columns.map((c) => ({
          label: `Stop ${c.name}`,
          link: { type: "StopColumn", column: c.name } as Link,
        })),
      ];
    }
    if (control.kind === "Fader" || control.kind === "Knob") {
      return columns.flatMap((c) =>
        chainOf(show, c.name).macros.map((m) => ({
          label: `Macro ${m.name} of ${c.name}`,
          link: { type: "Macro", column: c.name, name: m.name } as Link,
        })),
      );
    }
    return [];
  });

  function addSessionTarget(at: string) {
    const link = sessionTargets[Number(at)]?.link;
    if (link)
      onedit(updateControl(layout, page, index, { link: undefined, targets: [...targets, link] }));
  }

  /** The Session column whose chain "Map" shows (FR-489). */
  // @req FR-489
  const mapColumn = $derived(
    targets.map(mapColumnOfLink).find((c): c is string => c !== undefined),
  );
  let mapping = $state(false);
</script>

<div class="dock" role="region" aria-label="Selected control">
  <div class="head">
    <strong>{labelOf(control, show)}</strong>
    <small>{kindInfo(control.kind).name} · {control.w} × {control.h}</small>
    <button type="button" class="plain" onclick={onclose} aria-label="Close properties">✕</button>
  </div>

  <div class="fields">
    <!-- @req FR-396 -->
    <label>
      Label
      <input
        type="text"
        value={control.label ?? ""}
        placeholder={labelOf({ ...control, label: undefined }, show)}
        onchange={(e) =>
          onedit(setLabel(layout, page, index, (e.target as HTMLInputElement).value))}
      />
    </label>

    {#if behaviours.length > 0}
      <!-- @req FR-399, FR-401, FR-402 -->
      <label>
        Behaviour
        <select
          value={behaviour}
          onchange={(e) =>
            onedit(
              updateControl(layout, page, index, {
                behaviour: (e.target as HTMLSelectElement).value as Behaviour,
              }),
            )}
        >
          {#each behaviours as b (b)}
            <option value={b}>{b}</option>
          {/each}
        </select>
      </label>
    {/if}

    {#if (control.kind === "Fader" || control.kind === "Knob") && behaviour === "Attribute"}
      <!-- @req FR-411 -->
      <label>
        Attribute
        <select
          value={control.attribute ?? ""}
          onchange={(e) =>
            onedit(
              updateControl(layout, page, index, {
                attribute: (e.target as HTMLSelectElement).value as Attribute,
              }),
            )}
        >
          <option value="" disabled>choose …</option>
          {#each choices as c (c.attribute)}
            <option value={c.attribute}>{c.attribute} · {c.text}</option>
          {/each}
        </select>
      </label>
    {/if}

    {#if fixed && !(behaviour === "Attribute" && (control.kind === "Fader" || control.kind === "Knob"))}
      <!-- @req FR-415 -->
      <span class="fixed">Attribute: <strong>{fixed}</strong></span>
    {/if}

    {#if control.kind === "ColourMixer"}
      <!-- @req FR-407 -->
      <label>
        Mode
        <select
          value={control.mixer ?? "Rgb"}
          onchange={(e) =>
            onedit(
              updateControl(layout, page, index, {
                mixer: (e.target as HTMLSelectElement).value as MixerMode,
              }),
            )}
        >
          {#each MIXER_MODES as m (m)}
            <option value={m}>{m.replace("Uv", "+UV").toUpperCase()}</option>
          {/each}
        </select>
      </label>
    {/if}
  </div>

  {#if alone.length > 0}
    <!-- @req FR-413 -->
    <p class="note">
      Left alone: {alone.join(", ")}
      {alone.length === 1 ? "has" : "have"} no {control.attribute}
      channel.
    </p>
  {/if}

  <!-- @req FR-392, FR-393, FR-410, FR-424, FR-425 -->
  {#if control.kind !== "Label"}
    <div class="targets">
      <span class="caption">Targets</span>
      {#each targets as t, i (i)}
        <span class="target">
          {targetName(t, show)}
          {#if PICKED.includes(t.type)}
            <label class={["send", { reduced: amountOf(t) < 100 }]}>
              <span class="visually-hidden">Send amount of {targetName(t, show)}</span>
              <input
                type="number"
                min="0"
                max="100"
                step="5"
                value={amountOf(t)}
                aria-label={`Send amount of ${targetName(t, show)}`}
                onchange={(e) => reshape(setSend(control, t, num(e)))}
              />
              %
            </label>
          {/if}
          <button
            type="button"
            class="plain"
            aria-label={`Remove ${targetName(t, show)}`}
            onclick={() => onedit(removeTarget(layout, page, index, i))}
          >
            ✕
          </button>
        </span>
      {:else}
        <small>None yet: drop an item from the drawer on the control.</small>
      {/each}
      <button type="button" onclick={() => (picking = true)}>
        Choose groups, fixtures, channels…
      </button>
      {#if sessionTargets.length > 0}
        <!-- @req FR-458 -->
        <select
          aria-label="Add a Session target"
          value=""
          onchange={(e) => {
            addSessionTarget((e.target as HTMLSelectElement).value);
            (e.target as HTMLSelectElement).value = "";
          }}
        >
          <option value="" disabled>Session …</option>
          {#each sessionTargets as t, i (i)}
            <option value={String(i)}>{t.label}</option>
          {/each}
        </select>
      {/if}
      {#if mapColumn}
        <!-- @req FR-489 -->
        <button type="button" onclick={() => (mapping = true)}>Map</button>
      {/if}
    </div>
  {/if}

  {#if shapeable}
    <!-- @req FR-416, FR-417, FR-418, FR-419 -->
    <div class="shaping" role="group" aria-label="Shape">
      <span class="caption">Shape</span>
      <label>
        From %
        <input
          type="number"
          min="0"
          max="100"
          value={shape.low}
          onchange={(e) => reshape(setShape(control, { low: num(e) }))}
        />
      </label>
      <label>
        To %
        <input
          type="number"
          min="0"
          max="100"
          value={shape.high}
          onchange={(e) => reshape(setShape(control, { high: num(e) }))}
        />
      </label>
      <label class="check">
        <input
          type="checkbox"
          checked={shape.invert}
          onchange={(e) =>
            reshape(setShape(control, { invert: (e.target as HTMLInputElement).checked }))}
        />
        Invert
      </label>
      <label>
        Curve
        <select
          value={shape.curve}
          onchange={(e) =>
            reshape(
              setShape(control, {
                curve: (e.target as HTMLSelectElement).value as Shape["curve"],
              }),
            )}
        >
          <option value="Linear">Linear</option>
          <option value="SCurve">S-curve</option>
          <option value="Square">Square (soft start)</option>
          <option value="Root">Root (fast start)</option>
        </select>
      </label>
      {#if shape.curve !== "Linear"}
        <label>
          Strength %
          <input
            type="range"
            min="0"
            max="100"
            value={shape.strength}
            onchange={(e) => reshape(setShape(control, { strength: num(e) }))}
          />
        </label>
      {/if}
      {#if fixtureCount >= 2}
        <label>
          Fan across the fixtures %
          <input
            type="range"
            min="-100"
            max="100"
            value={shape.fan}
            onchange={(e) => reshape(setShape(control, { fan: num(e) }))}
          />
          <output>{shape.fan}</output>
        </label>
      {/if}
    </div>
  {/if}

  {#if rows.length > 0}
    <!-- @req FR-414, FR-422, FR-423 -->
    <table class="reach" aria-label="Channels this control drives">
      <thead><tr><th>Fixture</th><th>Channel</th><th>Function</th><th>Out</th></tr></thead>
      <tbody>
        {#each rows as r (r.fixture)}
          {#if r.channels.length === 0}
            <tr class="alone">
              <td>{r.name}</td>
              <td colspan="3">{r.note}</td>
            </tr>
          {:else}
            {#each r.channels as c (c.address)}
              <tr>
                <td>{r.name}</td>
                <td>{c.universe}.{c.address}</td>
                <td>{c.function}</td>
                <td>{c.out}{c.unit === "%" ? " %" : ""}</td>
              </tr>
            {/each}
          {/if}
        {/each}
      </tbody>
    </table>
  {/if}

  <!-- @req FR-396 -->
  <div class="swatches" role="group" aria-label="Colour">
    <span class="caption">Colour</span>
    <button
      type="button"
      class="auto"
      aria-pressed={!control.colour}
      onclick={() => onedit(setColour(layout, page, index, null))}
    >
      Auto
    </button>
    {#each COLOUR_NAMES as c (c)}
      <button
        type="button"
        class="swatch"
        style:--swatch={COLOURS[c]}
        aria-label={c}
        aria-pressed={control.colour === c}
        onclick={() => onedit(setColour(layout, page, index, c))}
      ></button>
    {/each}
  </div>

  <!-- @req FR-395 -->
  <div class="steppers">
    <span class="caption">Size</span>
    <button
      type="button"
      aria-label="Narrower"
      onclick={() => onedit(resizeControlBy(layout, page, index, -1, 0))}
    >
      −
    </button>
    <span>{control.w} wide</span>
    <button
      type="button"
      aria-label="Wider"
      onclick={() => onedit(resizeControlBy(layout, page, index, 1, 0))}
    >
      +
    </button>
    <button
      type="button"
      aria-label="Lower"
      onclick={() => onedit(resizeControlBy(layout, page, index, 0, -1))}
    >
      −
    </button>
    <span>{control.h} high</span>
    <button
      type="button"
      aria-label="Higher"
      onclick={() => onedit(resizeControlBy(layout, page, index, 0, 1))}
    >
      +
    </button>
  </div>

  {#if control.kind === "ColourRow" || (control.kind === "Button" && targets[0]?.type === "Palette")}
    <!-- @req FR-406 -->
    <div class="colours">
      <span class="caption">
        {control.colours ? "Own colours" : `Palette ${paletteOf(control) ?? "—"} (shared)`}
      </span>
      {#each rowColours(control, show) as c (c.name)}
        <span class="colour">
          <input
            type="color"
            value={cssColour(c.colour)}
            aria-label={`Colour of ${c.name}`}
            onchange={(e) =>
              row({
                op: "recolour",
                name: c.name,
                colour: rgbOf((e.target as HTMLInputElement).value),
              })}
          />
          <input
            type="text"
            value={c.name}
            aria-label="Name"
            onchange={(e) =>
              row({ op: "rename", from: c.name, to: (e.target as HTMLInputElement).value })}
          />
          <button
            type="button"
            class="plain"
            aria-label={`Remove ${c.name}`}
            onclick={() => row({ op: "remove", name: c.name })}
          >
            ✕
          </button>
        </span>
      {/each}
      <span class="colour">
        <input
          type="text"
          placeholder="New colour"
          aria-label="New colour"
          bind:value={newColour}
        />
        <button
          type="button"
          disabled={newColour.trim() === ""}
          onclick={() => {
            row({
              op: "add",
              colour: { name: newColour.trim(), colour: { red: 100, green: 100, blue: 100 } },
            });
            newColour = "";
          }}
        >
          Add
        </button>
      </span>
      <label class="check">
        <input
          type="checkbox"
          checked={!!control.colours}
          onchange={(e) =>
            change(
              (e.target as HTMLInputElement).checked
                ? useOwnColours(control, show)
                : usePalette(control),
            )}
        />
        Own colours for this control only
      </label>
    </div>
  {/if}

  {#if control.kind === "Positions"}
    <!-- @req FR-409 -->
    <div class="positions">
      <div class="steppers">
        <select
          value={chosen}
          aria-label="Preset"
          onchange={(e) => (preset = Number((e.target as HTMLSelectElement).value))}
        >
          {#each presets as p, i (p.name)}
            <option value={i}>{p.name}</option>
          {/each}
        </select>
        <input
          type="text"
          value={presets[chosen]?.name}
          aria-label="Preset name"
          onchange={(e) =>
            change(renamePreset(control, chosen, (e.target as HTMLInputElement).value))}
        />
        <button type="button" onclick={() => change(addPreset(control))}>Add</button>
        <button
          type="button"
          disabled={presets.length < 2}
          onclick={() => change(deletePreset(control, chosen))}
        >
          Delete
        </button>
        <button
          type="button"
          class="primary"
          onclick={() => change(storePositions(control, show, selection, chosen))}
        >
          Store current positions
        </button>
        <label>
          Move time (s)
          <input
            type="number"
            min="0"
            step="0.1"
            value={(control.move_ms ?? 0) / 1000}
            onchange={(e) =>
              change(setMoveTime(control, Number((e.target as HTMLInputElement).value)))}
          />
        </label>
      </div>
      <table>
        <thead><tr><th>Fixture</th><th>Pan %</th><th>Tilt %</th></tr></thead>
        <tbody>
          {#each presetTable(control, show, selection, chosen) as r (r.fixture)}
            <tr>
              <td>{r.name}</td><td>{r.pan === null ? "—" : Math.round(r.pan)}</td><td>
                {r.tilt === null ? "—" : Math.round(r.tilt)}
              </td>
            </tr>
          {:else}
            <tr><td colspan="3">No fixture with pan and tilt among the targets.</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}

  <div class="actions">
    <!-- @req FR-397 -->
    <button type="button" onclick={() => onedit(duplicateControl(layout, page, index))}>
      Duplicate
    </button>
    <!-- @req FR-398 -->
    <button type="button" class="danger" onclick={() => onedit(deleteControl(layout, page, index))}>
      Delete
    </button>
  </div>
</div>

{#if mapping && mapColumn}
  <!-- @req FR-489 -->
  <Panel title="Chain of {mapColumn}" mode="drawer" onclose={() => (mapping = false)}>
    <ChainView {show} {send} column={mapColumn} compact />
  </Panel>
{/if}

{#if picking}
  <TargetPicker
    {show}
    chosen={targets.filter((t) => PICKED.includes(t.type))}
    title={`Targets of ${labelOf(control, show)}`}
    onapply={applyPicked}
    onclose={() => (picking = false)}
  />
{/if}

<style>
  .dock {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px var(--pad);
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  .head {
    display: flex;
    align-items: baseline;
    gap: var(--gap);
  }
  .head small {
    flex: 1;
    color: var(--muted);
  }
  .fields,
  .targets,
  .swatches,
  .steppers,
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--gap);
  }
  .caption {
    font-size: var(--fs-label);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--muted);
    min-width: 4.5rem;
  }
  .target {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 0 0 0 8px;
    border: 1px solid var(--line-strong);
    border-radius: 999px;
    font-size: var(--fs-small);
  }
  .swatch {
    width: var(--control-h);
    min-width: var(--control-h);
    padding: 0;
    background: var(--swatch);
    border-color: var(--line-strong);
  }
  .swatch[aria-pressed="true"],
  .auto[aria-pressed="true"] {
    outline: 2px solid var(--text);
    outline-offset: 1px;
  }
  .steppers button {
    min-width: var(--control-h);
    padding: 0;
  }
  .colours,
  .positions {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .colour {
    display: flex;
    gap: 4px;
    align-items: center;
  }
  .colour input[type="color"] {
    width: var(--control-h);
    padding: 0;
  }
  .check {
    flex-direction: row;
    align-items: center;
    gap: 6px;
  }
  .fixed {
    font-size: var(--fs-small);
  }
  .shaping {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--gap);
  }
  .shaping input[type="number"],
  .send input {
    width: 4.5rem;
  }
  .send {
    flex-direction: row;
    align-items: center;
    gap: 2px;
    font-size: var(--fs-small);
  }
  .send.reduced {
    color: var(--accent);
    font-weight: 600;
  }
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  tr.alone td {
    color: var(--muted);
  }
  .note {
    margin: 0;
    color: var(--muted);
    font-size: var(--fs-small);
  }
  small {
    color: var(--muted);
    font-size: var(--fs-small);
  }
  table {
    border-collapse: collapse;
    font-size: var(--fs-small);
  }
  th,
  td {
    text-align: left;
    padding: 2px 8px 2px 0;
    font-variant-numeric: tabular-nums;
  }
</style>
