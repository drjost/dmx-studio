<script lang="ts">
  // The properties of the control selected in edit mode (FR-389): label,
  // targets, behaviour, colour and size, and the settings of its kind.
  import type { Behaviour } from "../protocol/Behaviour";
  import type { PaletteChange } from "../protocol/PaletteChange";
  import type { Attribute } from "../protocol/Attribute";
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
    presetTable,
    presetsOf,
    renamePreset,
    rowColours,
    setMoveTime,
    setPresetPosition,
    storePositions,
    useOwnColours,
    usePalette,
    type RowEdit,
  } from "../lib/controls";
  import {
    COLOURS,
    deleteControl,
    dropItem,
    drawerItems,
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
    type DrawerTab,
    type Edit,
  } from "../lib/pages";
  import { BEHAVIOUR_HELP, targetColour, typeName } from "../lib/livecard";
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
  import { DEFAULT_CHANGE, changeOf, cssColour, nameRemoval, rgbOf } from "../lib/palettes";
  import TargetPicker from "./TargetPicker.svelte";
  import { isPlain, legacyView } from "../lib/actions";
  import DisplayProperties from "./DisplayProperties.svelte";
  import ColourGridProperties from "./ColourGridProperties.svelte";
  import SceneListProperties from "./SceneListProperties.svelte";
  import { isDisplay, setDisplay } from "../lib/displays";
  import IndicatorPicker from "./IndicatorPicker.svelte";
  import { indicatorText } from "../lib/knobstripe";
  import { fedSwitches, linkSwitch, switchInputs, unlinkSwitch } from "../lib/effects";
  import { cellOf, columnsOf, launchable } from "../lib/session";

  let {
    layout,
    page,
    index,
    show,
    selection,
    send,
    onedit,
    oncopy,
    onclose,
    onmatrix,
  }: {
    layout: Layout;
    page: number;
    index: number;
    show: State;
    selection: number[];
    send: (message: ClientMessage) => void;
    onedit: (edit: Edit) => void;
    /** Places a linked copy on a page of a layout (FR-717). */
    oncopy: (layout: string, page: number) => void;
    onclose: () => void;
    /** Opens the connection matrix (FR-435). */
    onmatrix?: () => void;
  } = $props();

  const written: Control = $derived(layout.pages[page]!.controls[index]!);
  // @req FR-1054: a button with action lists shows as targets and behaviour.
  const control: Control = $derived(legacyView(written));
  // Lists that say more than one behaviour keep their behaviour.
  const mixed = $derived(!isPlain(written));
  // @req FR-950
  const switching = $derived(targetsOf(control).find((t) => t.type === "MasterPalette"));
  /** A button that switches the master palette operates nothing else. */
  function setSwitch(palette: string, change: PaletteChange) {
    onedit(
      updateControl(layout, page, index, {
        behaviour: "Palette",
        link: undefined,
        targets: [{ type: "MasterPalette", palette, change }],
      }),
    );
  }
  function setBehaviour(b: Behaviour) {
    const first = show.master_palette ?? show.palettes[0]?.name;
    if (b === "Palette") {
      if (first !== undefined) setSwitch(first, show.palette_change ?? DEFAULT_CHANGE);
      return;
    }
    onedit(
      updateControl(layout, page, index, {
        behaviour: b,
        ...(switching
          ? { link: undefined, targets: targets.filter((t) => t.type !== "MasterPalette") }
          : {}),
      }),
    );
  }
  const targets = $derived(targetsOf(control));
  const behaviour = $derived(behaviourOf(control));
  const behaviours = $derived(behavioursOf(control));
  const choices = $derived(attributeChoices(control, show, selection));
  const alone = $derived(behaviour === "Attribute" ? leftAlone(control, show, selection) : []);
  const MIXER_MODES: MixerMode[] = ["Rgb", "Rgbw", "Rgba", "Rgbaw", "RgbawUv"];
  const COLOUR_NAMES = Object.keys(COLOURS) as ControlColour[];

  const PICKED: Link["type"][] = ["Group", "GroupChannel", "Fixture", "Channel"];
  let picking = $state(false);
  let pickingIndicator = $state(false);
  /** Automatic is stored as no indicator (FR-915). */
  function setIndicator(indicator: Control["indicator"]) {
    change({ ...control, indicator });
    pickingIndicator = false;
  }
  // A source that is gone shows as Automatic (FR-904).
  const shown = $derived(indicatorText(control.indicator, show));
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
  // A channel value is the plain position: no shaping and no send amount (FR-721).
  const shapeable = $derived(
    (control.kind === "Fader" || control.kind === "Knob") && behaviour !== "ChannelValue",
  );
  const fixed = $derived(fixedAttribute(control));
  const fixtureCount = $derived(linkRows(control, show, selection, 0).length);
  const rows = $derived(linkRows(control, show, selection, currentLevel(control, show, selection)));
  const amountOf = (t: Link) => (PICKED.includes(t.type) ? sendOf(control, t) : 100);
  const num = (e: Event) => Number((e.target as HTMLInputElement).value);

  // @req FR-954
  /** A colour name in use that waits for its removal to be confirmed (FR-953). */
  let removing: { name: string; question: string } | null = $state(null);
  function row(edit: RowEdit, confirmed = false) {
    if (!control.colours && edit.op === "remove" && !confirmed) {
      const { question } = nameRemoval(show, edit.name);
      if (question) {
        removing = { name: edit.name, question };
        return;
      }
    }
    removing = null;
    const result = editRow(control, show, edit);
    for (const m of result.messages) send(m);
    change(result.control);
  }
  let newColour = $state("");

  /** Session targets a button can take: launches and stops (FR-458). */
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
    return [];
  });

  function addSessionTarget(at: string) {
    const link = sessionTargets[Number(at)]?.link;
    if (link)
      onedit(updateControl(layout, page, index, { link: undefined, targets: [...targets, link] }));
  }

  // @req FR-846
  const fed = $derived(control.kind === "Button" ? fedSwitches(show, control.name) : []);
  const free = $derived(
    control.kind === "Button"
      ? switchInputs(show).filter(
          (s) => !fed.some((f) => f.instance === s.instance && f.input === s.input),
        )
      : [],
  );
  function addSwitch(at: string) {
    const chosen = free[Number(at)];
    if (chosen) {
      for (const m of linkSwitch(show, control.name, chosen.instance, chosen.input)) send(m);
    }
  }

  /** The targets that are not groups, fixtures or channels: "What it operates" (FR-393). */
  const operated = $derived(targets.flatMap((t, i) => (PICKED.includes(t.type) ? [] : [{ t, i }])));
  const picked = $derived(targets.flatMap((t, i) => (PICKED.includes(t.type) ? [{ t, i }] : [])));
  /** Controls that show the box of fixtures and channels. */
  const reaching = $derived(
    control.kind !== "Label" &&
      control.kind !== "Crossfader" &&
      control.kind !== "SceneList" &&
      !isDisplay(control),
  );
  // @req FR-818
  const ADD_TABS: DrawerTab[] = ["Scenes", "Effects", "Groups", "Palettes", "Functions"];
  const addChoices = $derived(
    ADD_TABS.flatMap((tab) =>
      drawerItems(show, tab).map((entry, n) => ({ value: `${tab}|${String(n)}`, tab, ...entry })),
    ),
  );
  /** A target chosen in the "Add a target" list: the same as a drop of the drawer item on the control. */
  function addChosen(value: string) {
    const entry = addChoices.find((c) => c.value === value);
    if (entry) onedit(dropItem(layout, page, control.x, control.y, entry.item));
  }
  const hasRow = $derived(
    control.kind === "ColourRow" || (control.kind === "Button" && targets[0]?.type === "Palette"),
  );
</script>

<aside class="side" aria-label="Link">
  <div class="side-head" role="region" aria-label="Selected control">
    <div class="titles">
      <h2>{isDisplay(control) ? "Display" : "Link"}</h2>
      <span class="sub">{kindInfo(control.kind).name} · {control.w} × {control.h} cells</span>
    </div>
    <button type="button" class="plain close" onclick={onclose} aria-label="Close properties">
      ×
    </button>
  </div>

  <div class="side-body">
    <!-- @req FR-396 -->
    <label class="field">
      Label
      <input
        type="text"
        value={control.label ?? ""}
        placeholder={labelOf({ ...control, label: undefined }, show)}
        onchange={(e) =>
          onedit(setLabel(layout, page, index, (e.target as HTMLInputElement).value))}
      />
    </label>

    {#if isDisplay(control)}
      <!-- @req FR-907, FR-908 -->
      <DisplayProperties
        {control}
        {show}
        {send}
        onset={(change) => onedit(setDisplay(layout, page, index, change))}
      />
    {:else if control.kind !== "Label"}
      <!-- @req FR-392, FR-393, FR-458 -->
      <div class="field">
        <span>What it operates</span>
        {#each operated as { t, i } (i)}
          <div class="row">
            <span class="mark" style:background={targetColour(t)}></span>
            <div class="what">
              <strong>{targetName(t, show)}</strong>
              <small>{typeName(t)}</small>
            </div>
            <button
              type="button"
              class="plain x"
              aria-label={`Remove ${targetName(t, show)}`}
              onclick={() => onedit(removeTarget(layout, page, index, i))}
            >
              ×
            </button>
          </div>
        {/each}
        <!-- @req FR-846 -->
        {#each fed as s (`${s.instance}|${s.input}`)}
          <div class="row">
            <span class="mark" style:background={targetColour({ type: "Effect", name: s.instance })}
            ></span>
            <div class="what">
              <strong>{s.instance} · {s.input}</strong>
              <small>Switch input</small>
            </div>
            <button
              type="button"
              class="plain x"
              aria-label={`Remove ${s.instance} · ${s.input}`}
              onclick={() => {
                for (const m of unlinkSwitch(show, s.instance, s.input)) send(m);
              }}
            >
              ×
            </button>
          </div>
        {/each}
        {#if free.length > 0}
          <select
            class="add"
            aria-label="Add a Switch input"
            value=""
            onchange={(e) => {
              addSwitch((e.target as HTMLSelectElement).value);
              (e.target as HTMLSelectElement).value = "";
            }}
          >
            <option value="">+ Switch input of an effect (Flash or Toggle)</option>
            {#each free as s, i (`${s.instance}|${s.input}`)}
              <option value={String(i)}>{s.instance} · {s.input}</option>
            {/each}
          </select>
        {/if}
        <select
          class="add"
          aria-label="Add a target"
          value=""
          onchange={(e) => {
            addChosen((e.target as HTMLSelectElement).value);
            (e.target as HTMLSelectElement).value = "";
          }}
        >
          <option value="">+ Add a target (or drag one onto the control)</option>
          {#each ADD_TABS as tab (tab)}
            {const group = $derived(addChoices.filter((c) => c.tab === tab))}
            {#if group.length > 0}
              <optgroup label={tab}>
                {#each group as c (c.value)}
                  <option value={c.value}>{c.name}</option>
                {/each}
              </optgroup>
            {/if}
          {/each}
        </select>
        {#if sessionTargets.length > 0}
          <!-- @req FR-458 -->
          <select
            class="add"
            aria-label="Add a Session target"
            value=""
            onchange={(e) => {
              addSessionTarget((e.target as HTMLSelectElement).value);
              (e.target as HTMLSelectElement).value = "";
            }}
          >
            <option value="">+ Session …</option>
            {#each sessionTargets as t, i (i)}
              <option value={String(i)}>{t.label}</option>
            {/each}
          </select>
        {/if}
      </div>
    {/if}

    {#if reaching && behaviour !== "Palette"}
      <div class="box">
        <div class="boxhead">
          <span class="caption">Fixtures &amp; channels</span>
          <button type="button" class="plain link" onclick={() => onmatrix?.()}>
            Connection matrix
          </button>
        </div>
        <!-- @req FR-410, FR-424, FR-425 -->
        <div class="chips">
          {#each picked as { t, i } (i)}
            <span class="chip">
              <span class="mark small" style:background={targetColour(t)}></span>
              {targetName(t, show)}
              {#if behaviour !== "ChannelValue" && control.kind !== "ColourGrid"}
                <label
                  class={["send", { reduced: amountOf(t) < 100 }]}
                  title="Send: how much of this control reaches this target"
                >
                  send
                  <input
                    type="number"
                    class="mono"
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
                class="plain x"
                aria-label={`Remove ${targetName(t, show)}`}
                onclick={() => onedit(removeTarget(layout, page, index, i))}
              >
                ×
              </button>
            </span>
          {/each}
        </div>
        <button type="button" class="dashed" onclick={() => (picking = true)}>
          <svg
            width="16"
            height="16"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            aria-hidden="true"
          >
            <circle cx="11" cy="11" r="6"></circle><path d="M20 20l-4.5-4.5"></path>
          </svg>
          Choose groups, fixtures, channels…
        </button>

        {#if (control.kind === "Fader" || control.kind === "Knob") && behaviour === "Attribute"}
          <!-- @req FR-411 -->
          <label class="field">
            Attribute · only those the fixtures have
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
        {#if alone.length > 0}
          <!-- @req FR-413 -->
          <p class="warnline">
            Left alone: {alone.join(", ")}
            {alone.length === 1 ? "has" : "have"} no {control.attribute}
            channel.
          </p>
        {/if}

        {#if rows.length > 0}
          <!-- @req FR-414, FR-422, FR-423 -->
          <table class="reach" aria-label="Channels this control drives">
            <thead>
              <tr>
                <th scope="col">Fixture</th>
                <th scope="col">Channel</th>
                <th scope="col">Function</th>
                <th scope="col" class="out">Out</th>
              </tr>
            </thead>
            <tbody>
              {#each rows as r (r.fixture)}
                {#if r.channels.length === 0}
                  <tr class="alone">
                    <th scope="row">{r.name}</th>
                    <td colspan="3">{r.note}</td>
                  </tr>
                {:else}
                  {#each r.channels as c (c.address)}
                    <tr>
                      <th scope="row">{r.name}</th>
                      <td class="mono">{c.universe}.{c.address}</td>
                      <td>{c.function}</td>
                      <td class="mono out">{c.out}{c.unit === "%" ? " %" : ""}</td>
                    </tr>
                  {/each}
                {/if}
              {/each}
            </tbody>
          </table>
        {/if}

        {#if shapeable}
          <!-- @req FR-416, FR-417, FR-418, FR-419 -->
          <div class="shaping" role="group" aria-label="Shape">
            <div class="two">
              <label class="field">
                From <span class="mono val">{shape.low} %</span>
                <input
                  type="range"
                  min="0"
                  max="100"
                  value={shape.low}
                  aria-label="From %"
                  onchange={(e) => reshape(setShape(control, { low: num(e) }))}
                />
              </label>
              <label class="field">
                To <span class="mono val">{shape.high} %</span>
                <input
                  type="range"
                  min="0"
                  max="100"
                  value={shape.high}
                  aria-label="To %"
                  onchange={(e) => reshape(setShape(control, { high: num(e) }))}
                />
              </label>
            </div>
            <div class="two centre">
              <label class="check">
                <input
                  type="checkbox"
                  checked={shape.invert}
                  onchange={(e) =>
                    reshape(setShape(control, { invert: (e.target as HTMLInputElement).checked }))}
                />
                Invert
              </label>
              <label class="check grow">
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
            </div>
            {#if shape.curve !== "Linear"}
              <label class="field">
                Strength <span class="mono val">{shape.strength} %</span>
                <input
                  type="range"
                  min="0"
                  max="100"
                  value={shape.strength}
                  aria-label="Strength %"
                  onchange={(e) => reshape(setShape(control, { strength: num(e) }))}
                />
              </label>
            {/if}
            {#if fixtureCount >= 2}
              <label class="field">
                Fan across the fixtures
                <span class="mono val">
                  {shape.fan === 0 ? "off: same value for all" : `${shape.fan} %`}
                </span>
                <input
                  type="range"
                  min="-100"
                  max="100"
                  value={shape.fan}
                  aria-label="Fan across the fixtures %"
                  onchange={(e) => reshape(setShape(control, { fan: num(e) }))}
                />
              </label>
            {/if}
          </div>
        {/if}
      </div>
    {/if}

    {#if behaviours.length > 0 || control.kind === "ColourMixer"}
      <div class="field">
        <span>How it behaves</span>
        {#if mixed}
          <span class="help">This button runs a list of actions on press and on release.</span>
        {:else if behaviours.length > 0}
          <!-- @req FR-399, FR-401, FR-402 -->
          <div class="segment" role="group" aria-label="Behaviour">
            {#each behaviours as b (b)}
              <button
                type="button"
                class={{ on: behaviour === b }}
                aria-pressed={behaviour === b}
                title={BEHAVIOUR_HELP[b]}
                onclick={() => setBehaviour(b)}
              >
                {b === "ChannelValue" ? "Channel value" : b}
              </button>
            {/each}
          </div>
          <span class="help">{BEHAVIOUR_HELP[behaviour]}</span>
        {/if}
        {#if behaviour === "Palette" && switching}
          <!-- @req FR-950 -->
          <label class="field">
            Master palette
            <select
              value={switching.palette}
              onchange={(e) => setSwitch((e.target as HTMLSelectElement).value, switching.change)}
            >
              {#each show.palettes as p (p.name)}
                <option value={p.name}>{p.name}</option>
              {/each}
            </select>
          </label>
          <label class="field">
            Change
            <select
              value={switching.change.fade ? "Fade" : "Cut"}
              onchange={(e) =>
                setSwitch(
                  switching.palette,
                  changeOf(
                    (e.target as HTMLSelectElement).value === "Fade",
                    switching.change.fade_ms / 1000,
                  ),
                )}
            >
              <option value="Cut">Cut</option>
              <option value="Fade">Fade</option>
            </select>
          </label>
          {#if switching.change.fade}
            <label class="field">
              Fade time in seconds
              <input
                type="number"
                min="0.1"
                max="30"
                step="0.1"
                value={switching.change.fade_ms / 1000}
                onchange={(e) =>
                  setSwitch(switching.palette, changeOf(true, Number(e.currentTarget.value)))}
              />
            </label>
          {/if}
        {/if}
        {#if control.kind === "ColourMixer"}
          <!-- @req FR-407 -->
          <label class="field">
            Colour channels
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
    {/if}

    {#if control.kind === "SceneList"}
      <!-- @req FR-1138 -->
      <SceneListProperties
        {show}
        chosen={control.scenes ?? []}
        onchange={(scenes) => onedit(updateControl(layout, page, index, { scenes }))}
      />
    {/if}

    {#if control.kind === "ColourGrid"}
      <!-- @req FR-1165, FR-1166 -->
      <!-- Both fields, so that switching the intensity off removes it. -->
      <ColourGridProperties
        {control}
        onchange={(next) =>
          onedit(
            updateControl(layout, page, index, {
              grid: next.grid,
              grid_intensity: next.grid_intensity,
            }),
          )}
      />
    {/if}

    {#if control.kind === "Fader" && targets[0]?.type !== "Crossfader"}
      <!-- @req FR-904, FR-905 -->
      <div class="field">
        <span>Colour stripe in the knob</span>
        <div class="segment" role="group" aria-label="Indicator">
          <button
            type="button"
            class={{ on: shown === "Automatic" }}
            aria-pressed={shown === "Automatic"}
            onclick={() => setIndicator(undefined)}
          >
            Automatic
          </button>
          <button
            type="button"
            class={{ on: shown === "None" }}
            aria-pressed={shown === "None"}
            onclick={() => setIndicator({ type: "Off" })}
          >
            None
          </button>
          <button
            type="button"
            class={{ on: shown !== "Automatic" && shown !== "None" }}
            aria-pressed={shown !== "Automatic" && shown !== "None"}
            onclick={() => (pickingIndicator = true)}
          >
            {shown !== "Automatic" && shown !== "None" ? shown : "Source…"}
          </button>
        </div>
        <span class="help">
          {shown === "Automatic"
            ? "Shows the light of the first fixture the fader reaches."
            : shown === "None"
              ? "The knob has no stripe."
              : "Shows this source; the fader does not operate it."}
        </span>
      </div>
    {/if}

    {#if hasRow}
      <!-- @req FR-954 -->
      <div class="field">
        <span>Colours of the buttons</span>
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
        <span class="help">
          {control.colours
            ? "Only this control changes. The colour names stay as they are."
            : `Changes the colour names and the master palette “${show.master_palette ?? "—"}”: every scene and control that uses a name follows.`}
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
            <span class="mono hex">{cssColour(c.colour)}</span>
            <button
              type="button"
              class="plain x"
              aria-label={`Remove ${c.name}`}
              onclick={() => row({ op: "remove", name: c.name })}
            >
              ×
            </button>
          </span>
        {/each}
        {#if removing}
          <!-- @req FR-953 -->
          <p class="warnline" role="alert">{removing.question}</p>
          <span class="colour">
            <button
              type="button"
              class="dashed"
              onclick={() => row({ op: "remove", name: removing!.name }, true)}
            >
              Remove anyway
            </button>
            <button type="button" class="dashed" onclick={() => (removing = null)}>Cancel</button>
          </span>
        {/if}
        <span class="colour">
          <input
            type="text"
            placeholder="New colour"
            aria-label="New colour"
            bind:value={newColour}
          />
          <button
            type="button"
            class="dashed"
            disabled={newColour.trim() === ""}
            onclick={() => {
              row({
                op: "add",
                colour: { name: newColour.trim(), colour: { red: 100, green: 100, blue: 100 } },
              });
              newColour = "";
            }}
          >
            + Add colour
          </button>
        </span>
      </div>
    {/if}

    {#if control.kind === "Positions"}
      <!-- @req FR-409 -->
      <div class="field">
        <span>Positions · each fixture has its own pan and tilt</span>
        <div class="chips">
          {#each presets as p, i (p.name)}
            <button
              type="button"
              class={["pill", { on: i === chosen }]}
              aria-pressed={i === chosen}
              onclick={() => (preset = i)}
            >
              {p.name}
            </button>
          {/each}
          <button type="button" class="pill dashed" onclick={() => change(addPreset(control))}>
            + Add
          </button>
        </div>
        <label class="field">
          Name
          <input
            type="text"
            value={presets[chosen]?.name}
            aria-label="Preset name"
            onchange={(e) =>
              change(renamePreset(control, chosen, (e.target as HTMLInputElement).value))}
          />
        </label>
        <table class="reach" aria-label="Pan and tilt of the preset">
          <thead>
            <tr>
              <th scope="col">Fixture</th>
              <th scope="col">Pan %</th>
              <th scope="col">Tilt %</th>
            </tr>
          </thead>
          <tbody>
            {#each presetTable(control, show, selection, chosen) as r (r.fixture)}
              <tr>
                <th scope="row">{r.name}</th>
                <td>
                  <input
                    type="text"
                    inputmode="numeric"
                    class="mono cellinput"
                    aria-label={`Pan of ${r.name}`}
                    value={r.pan === null ? "" : Math.round(r.pan)}
                    onchange={(e) =>
                      change(
                        setPresetPosition(
                          control,
                          chosen,
                          r.fixture,
                          "pan",
                          Number((e.target as HTMLInputElement).value),
                        ),
                      )}
                  />
                </td>
                <td>
                  <input
                    type="text"
                    inputmode="numeric"
                    class="mono cellinput"
                    aria-label={`Tilt of ${r.name}`}
                    value={r.tilt === null ? "" : Math.round(r.tilt)}
                    onchange={(e) =>
                      change(
                        setPresetPosition(
                          control,
                          chosen,
                          r.fixture,
                          "tilt",
                          Number((e.target as HTMLInputElement).value),
                        ),
                      )}
                  />
                </td>
              </tr>
            {:else}
              <tr class="alone">
                <td colspan="3">No fixture with pan and tilt among the targets.</td>
              </tr>
            {/each}
          </tbody>
        </table>
        <div class="two">
          <button
            type="button"
            class="store"
            title="Takes the current pan and tilt of every connected fixture"
            onclick={() => change(storePositions(control, show, selection, chosen))}
          >
            Store current positions
          </button>
          <button
            type="button"
            class="danger fit"
            disabled={presets.length < 2}
            onclick={() => change(deletePreset(control, chosen))}
          >
            Delete
          </button>
        </div>
        <label class="check">
          Move time
          <input
            type="number"
            class="mono short"
            min="0"
            step="0.1"
            value={(control.move_ms ?? 0) / 1000}
            onchange={(e) =>
              change(setMoveTime(control, Number((e.target as HTMLInputElement).value)))}
          />
          s
        </label>
      </div>
    {/if}

    <!-- @req FR-396 -->
    <div class="field" role="group" aria-label="Colour">
      <span>Colour</span>
      <div class="swatches">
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
        <button
          type="button"
          class="auto"
          aria-pressed={!control.colour}
          onclick={() => onedit(setColour(layout, page, index, null))}
        >
          Auto
        </button>
      </div>
    </div>

    <!-- @req FR-395 -->
    <div class="two sizes">
      <div class="field">
        <span>Width</span>
        <div class="stepper">
          <button
            type="button"
            aria-label="Narrower"
            onclick={() => onedit(resizeControlBy(layout, page, index, -1, 0))}
          >
            −
          </button>
          <span class="mono" aria-label={`${control.w} wide`}>{control.w}</span>
          <button
            type="button"
            aria-label="Wider"
            onclick={() => onedit(resizeControlBy(layout, page, index, 1, 0))}
          >
            +
          </button>
        </div>
      </div>
      <div class="field">
        <span>Height</span>
        <div class="stepper">
          <button
            type="button"
            aria-label="Lower"
            onclick={() => onedit(resizeControlBy(layout, page, index, 0, -1))}
          >
            −
          </button>
          <span class="mono" aria-label={`${control.h} high`}>{control.h}</span>
          <button
            type="button"
            aria-label="Higher"
            onclick={() => onedit(resizeControlBy(layout, page, index, 0, 1))}
          >
            +
          </button>
        </div>
      </div>
    </div>
  </div>

  <div class="side-foot">
    <!-- @req FR-397 -->
    <!-- @req FR-717 -->
    <select
      aria-label="Linked copy"
      title="Place the same control on another page"
      value=""
      onchange={(e) => {
        const select = e.target as HTMLSelectElement;
        if (select.value !== "") {
          const [l, p] = JSON.parse(select.value) as [string, number];
          oncopy(l, p);
        }
        select.value = "";
      }}
    >
      <option value="">Linked copy …</option>
      {#each show.layouts as l (l.name)}
        {#each l.pages as p, i (p.name)}
          <option value={JSON.stringify([l.name, i])}>
            {show.layouts.length > 1 ? `${l.name} › ${p.name}` : p.name}
          </option>
        {/each}
      {/each}
    </select>
    <button type="button" onclick={() => onedit(duplicateControl(layout, page, index))}>
      Duplicate
    </button>
    <!-- @req FR-398 -->
    <button type="button" class="danger" onclick={() => onedit(deleteControl(layout, page, index))}>
      Delete
    </button>
  </div>
</aside>

{#if pickingIndicator}
  <IndicatorPicker {show} onpick={setIndicator} onclose={() => (pickingIndicator = false)} />
{/if}

{#if picking}
  <TargetPicker
    {show}
    chosen={targets.filter((t) => PICKED.includes(t.type))}
    title={`What “${labelOf(control, show)}” operates`}
    onapply={applyPicked}
    colour={control.kind === "ColourPicker"}
    onclose={() => (picking = false)}
  />
{/if}

<style>
  /* The Link panel of the board Live (ADR-0090): 360 px beside the page. */
  .side {
    flex: none;
    width: 360px;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    border-left: 1px solid var(--line);
    background: var(--surface);
    min-height: 0;
  }
  .side-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 14px 16px;
    border-bottom: 1px solid var(--line);
  }
  .titles {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .titles h2 {
    margin: 0;
  }
  .sub {
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .close {
    width: 40px;
    padding: 0;
    font-size: 18px;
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
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: var(--fs-small);
    font-weight: 600;
    color: var(--muted);
  }
  .field input[type="text"],
  .field input:not([type]),
  .field select {
    font-size: var(--fs);
    font-weight: 400;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 48px;
    padding: 6px 6px 6px 12px;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--surface-2);
  }
  .mark {
    width: 10px;
    height: 10px;
    border-radius: 3px;
    flex: none;
  }
  .mark.small {
    width: 8px;
    height: 8px;
    border-radius: 2px;
  }
  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .what strong {
    font-size: 14px;
    color: var(--text);
  }
  .x {
    width: 36px;
    min-width: 36px;
    height: 36px;
    min-height: 36px;
    padding: 0;
    color: var(--muted);
    font-size: 16px;
  }
  .add {
    border-style: dashed;
    border-color: var(--line-strong);
    color: var(--muted);
    font-size: var(--fs-button);
    font-weight: 400;
  }
  .box {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--bg);
  }
  .boxhead {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .caption {
    font-size: var(--fs-small);
    font-weight: 600;
    color: var(--muted);
  }
  .link {
    min-height: 0;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--info);
    font-size: var(--fs-small);
    font-weight: 400;
    text-decoration: underline;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
    padding: 0 4px 0 10px;
    border-radius: 8px;
    border: 1px solid var(--line-strong);
    background: var(--surface-2);
    font-size: 13px;
    font-weight: 600;
  }
  .chip .x {
    width: 26px;
    min-width: 26px;
    height: 26px;
    min-height: 26px;
  }
  .send {
    display: flex;
    flex-direction: row;
    white-space: nowrap;
    align-items: center;
    gap: 2px;
    margin-left: 4px;
    font-size: 11px;
    font-weight: 600;
    color: var(--muted);
  }
  .send input {
    width: 46px;
    min-height: 24px;
    height: 24px;
    padding: 0 4px;
    font-size: 12px;
    text-align: right;
  }
  .send.reduced {
    color: var(--warn);
  }
  .send.reduced input {
    color: var(--warn);
    border-color: var(--warn);
  }
  .dashed {
    border-style: dashed;
    border-color: var(--accent-line);
    background: var(--bg);
    color: var(--accent-text);
    font-size: var(--fs-button);
  }
  .fixed {
    font-size: 13px;
  }
  .warnline {
    margin: 0;
    font-size: var(--fs-small);
    color: var(--warn-text);
    line-height: 1.4;
  }
  .reach {
    width: 100%;
    border-collapse: separate;
    border-spacing: 0;
    overflow: clip;
    border: 1px solid var(--line);
    border-radius: 8px;
    font-size: var(--fs-small);
  }
  .reach th,
  .reach td {
    padding: 6px 8px;
    text-align: left;
    font-variant-numeric: tabular-nums;
    border-bottom: 1px solid var(--line-soft);
  }
  .reach thead th {
    color: var(--muted);
    font-weight: 600;
    border-bottom-color: var(--line);
  }
  .reach tbody th {
    font-weight: 600;
  }
  .reach .out {
    text-align: right;
    color: var(--warn);
  }
  .reach tr.alone td {
    color: var(--muted);
  }
  .shaping {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-top: 6px;
    border-top: 1px solid var(--line);
  }
  .two {
    display: flex;
    gap: 10px;
  }
  .two > * {
    flex: 1;
    min-width: 0;
  }
  .two.centre {
    align-items: center;
  }
  .val {
    color: var(--text);
  }
  .check {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 8px;
    min-height: 36px;
    font-size: 13px;
    font-weight: 400;
    color: var(--text);
  }
  .check.grow select {
    flex: 1;
  }
  .check .short {
    width: 64px;
    min-height: 36px;
  }
  .segment {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
  }
  .segment button {
    min-height: 44px;
    padding: 0;
    color: var(--muted);
    border-color: var(--line-strong);
  }
  .segment button.on {
    border-color: var(--accent);
    background: var(--accent-bg);
    color: var(--text);
  }
  .help {
    font-weight: 400;
    line-height: 1.4;
  }
  .colour {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .colour input[type="color"] {
    width: 44px;
    padding: 2px;
  }
  .colour input[type="text"] {
    flex: 1;
    min-width: 0;
  }
  .hex {
    width: 58px;
    font-size: 11px;
    font-weight: 400;
    color: var(--muted);
  }
  .pill {
    min-height: 36px;
    padding: 0 12px;
    font-size: 13px;
  }
  .pill.on {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  .cellinput {
    width: 100%;
    box-sizing: border-box;
    min-height: 34px;
    padding: 0 8px;
  }
  .store {
    border-color: var(--accent-line);
    background: var(--accent-bg);
    color: var(--accent-bright);
  }
  .fit {
    flex: none;
    padding: 0 12px;
  }
  .swatches {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    gap: 6px;
  }
  .swatch {
    height: 36px;
    min-height: 36px;
    padding: 0;
    background: var(--swatch);
    border-color: var(--line-strong);
  }
  .swatch[aria-pressed="true"] {
    border: 3px solid #fff;
  }
  .auto {
    min-height: 36px;
    padding: 0;
    font-size: 12px;
  }
  .auto[aria-pressed="true"] {
    border: 2px solid #fff;
  }
  .stepper {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .stepper button {
    width: 44px;
    padding: 0;
    font-size: 18px;
  }
  .stepper span {
    flex: 1;
    text-align: center;
    color: var(--text);
    font-size: var(--fs);
  }
  small {
    color: var(--muted);
    font-size: var(--fs-small);
  }
  @media (max-width: 1023px) {
    .side {
      width: auto;
      border-left: 0;
      border-top: 1px solid var(--line);
    }
  }
</style>
