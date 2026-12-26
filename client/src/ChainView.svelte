<script lang="ts">
  // The device chain of one Session column (ADR-0061; prototype board
  // Devices): device browser, the chain from the clip through the devices to
  // the fixtures with every device as a card, the result of the whole chain
  // and the macros of the column. Chains are edited live; Undo takes a change
  // back (FR-547). The server computes the output; this view only draws.
  import type { Attribute } from "./protocol/Attribute";
  import type { Chain } from "./protocol/Chain";
  import type { ChainTarget } from "./protocol/ChainTarget";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { Device } from "./protocol/Device";
  import type { Link } from "./protocol/Link";
  import type { Param } from "./protocol/Param";
  import type { State } from "./protocol/State";
  import { channelName } from "./lib/channelnames";
  import ParamPicker from "./components/ParamPicker.svelte";
  import TargetPicker from "./components/TargetPicker.svelte";
  import "./screens/board.css";
  import {
    BEAT_STEPS,
    BROWSER,
    ChainHistory,
    addDeviceMessage,
    addPresetMessage,
    chainOf,
    chainResult,
    describe,
    duplicateDevice,
    effectPreview,
    formulaPlot,
    fixtureDots,
    flashWarning,
    joinLabel,
    kindLabel,
    limitError,
    loopPath,
    macroDrivers,
    macroLabel,
    modulatedNow,
    modulationMessage,
    modulationsOf,
    moveDeviceMessage,
    movementDots,
    movementPath,
    newDevice,
    linksToTargets,
    targetsToLinks,
    offersLayer,
    paramLabel,
    paramValue,
    parameters,
    pasteSettings,
    removeDeviceMessage,
    runningFormula,
    savePresetMessage,
    setMacroMessage,
    shapePoints,
    updateDeviceMessage,
    withFormula,
    withParam,
    type DeviceSetting,
    type ParamControl,
  } from "./lib/chains";
  import {
    BROWSER_ICONS,
    LINE_COLOURS,
    KIND_COLOURS,
    deviceColour,
    deviceIcon,
    paramKey,
    paramText,
    pickDevices,
  } from "./lib/chainboard";
  import { groupColour } from "./lib/groupcolours";
  import { cloneData } from "./lib/clone";
  import { formulaError } from "./lib/expression";
  import { beatNow, columnsOf, sessionOf, tempoOf } from "./lib/session";

  let {
    show,
    send,
    column = $bindable(),
    compact = false,
    onflow,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    /** The column whose chain is shown (FR-460). */
    column: string | undefined;
    /** In place on a Live control or a group channel: no column list (FR-489). */
    compact?: boolean;
    /** Opens Signal flow from the OUT card. */
    onflow?: () => void;
  } = $props();

  const columns = $derived(columnsOf(show));
  const current = $derived(columns.find((c) => c.name === column) ?? columns[0]);
  const name = $derived(current?.name ?? "");
  const chain: Chain = $derived(current ? chainOf(show, name) : { devices: [], macros: [] });
  const session = $derived(sessionOf(show));
  const bpm = $derived(tempoOf(show));

  let notice = $state("");
  let refused = $state("");

  // ---- live phases (FR-469, FR-470) -------------------------------------
  const reduced =
    typeof window !== "undefined" && typeof window.matchMedia === "function"
      ? window.matchMedia("(prefers-reduced-motion: reduce)").matches
      : false;
  let now = $state(Date.now());
  $effect(() => {
    if (reduced) {
      const id = setInterval(() => (now = Date.now()), 500);
      return () => clearInterval(id);
    }
    let id = 0;
    const step = () => {
      now = Date.now();
      id = requestAnimationFrame(step);
    };
    id = requestAnimationFrame(step);
    return () => cancelAnimationFrame(id);
  });
  const phases = $derived(
    new Map(
      (session.phases ?? [])
        .filter((p) => p.column === name)
        .map((p) => [p.id, p.phase + ((now - session.at_ms) / 1000) * p.rate] as [number, number]),
    ),
  );
  const fixtureCount = $derived(
    Math.max(1, show.groups.find((g) => g.name === name)?.fixtures.length ?? 1),
  );

  // ---- editing with undo (FR-547) ---------------------------------------
  const history = new ChainHistory();
  let undoLabel = $state("");
  let undoTimer: ReturnType<typeof setTimeout> | undefined;

  function change(label: string, ...messages: ClientMessage[]) {
    history.record(name, chain, label);
    undoLabel = label;
    if (undoTimer) clearTimeout(undoTimer);
    undoTimer = setTimeout(() => (undoLabel = ""), 8000);
    refused = "";
    for (const message of messages) send(message);
  }

  // @req FR-547
  function undo() {
    const message = history.undo();
    if (message) send(message);
    undoLabel = history.last() ?? "";
  }

  function onkey(event: KeyboardEvent) {
    const target = event.target as HTMLElement | null;
    if (target && ["INPUT", "SELECT", "TEXTAREA"].includes(target.tagName)) return;
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "z") {
      event.preventDefault();
      undo();
    }
  }

  // ---- devices ------------------------------------------------------------
  // @req FR-462, FR-463, FR-554
  function add(label: string, kind: Device["kind"]) {
    const limit = limitError(chain, "device");
    if (limit) {
      refused = limit;
      return;
    }
    change(`Added ${label}`, addDeviceMessage(name, newDevice(label, kind, show, name)));
  }

  function update(device: Device, label = `Changed ${device.name}`) {
    change(label, updateDeviceMessage(name, device));
  }

  // @req FR-464
  function toggle(device: Device) {
    update(
      { ...device, on: !device.on },
      `${device.on ? "Switched off" : "Switched on"} ${device.name}`,
    );
  }

  // @req FR-465
  function move(device: Device, by: number) {
    const index = chain.devices.findIndex((d) => d.id === device.id);
    const to = index + by;
    if (to < 0 || to >= chain.devices.length) return;
    change(`Moved ${device.name}`, moveDeviceMessage(name, device.id, to));
  }

  // @req FR-466
  function remove(device: Device) {
    change(`Removed ${device.name}`, removeDeviceMessage(name, device.id));
  }

  // ---- copy, paste, duplicate (FR-548) ---------------------------------
  let clipboard: Device | undefined = $state();
  const SETTINGS: { value: DeviceSetting; label: string }[] = [
    { value: "shape", label: "Shape" },
    { value: "size", label: "Depth or size" },
    { value: "speed", label: "Speed" },
    { value: "spread", label: "Spread and order" },
    { value: "mode", label: "Adds or replaces" },
    { value: "fades", label: "Fade times" },
    { value: "targets", label: "Acts on" },
    { value: "effect", label: "Effect settings" },
  ];
  let chosen: DeviceSetting[] = $state(["size", "speed", "spread"]);

  // @req FR-548
  function paste(device: Device) {
    if (!clipboard) return;
    update(pasteSettings(device, clipboard, chosen), `Pasted onto ${device.name}`);
  }

  // @req FR-548, FR-554
  function duplicate(device: Device) {
    const limit = limitError(chain, "device");
    if (limit) {
      refused = limit;
      return;
    }
    const copy = duplicateDevice(chain, device.id);
    if (copy) change(`Duplicated ${device.name}`, addDeviceMessage(name, copy.device, copy.at));
  }

  // ---- presets (FR-546) ---------------------------------------------------
  let presetName = $state("");
  // @req FR-546
  function savePreset() {
    const preset = presetName.trim();
    if (!preset) return;
    send(savePresetMessage(name, preset));
    notice = `Saved the chain of ${name} as "${preset}".`;
    presetName = "";
  }

  // ---- acts on (FR-474, FR-475, FR-550) ----------------------------------
  let picking: Device | undefined = $state();

  function openPicker(device: Device) {
    picking = device;
  }

  // @req FR-474, FR-475
  function applyPicker(links: Link[]) {
    if (!picking) return;
    const acts_on = linksToTargets(links, show, name, picking.kind.type === "Movement");
    update({ ...picking, acts_on }, `Changed what ${picking.name} acts on`);
    picking = undefined;
  }

  // ---- modulation (FR-483, FR-484, FR-549) -------------------------------
  /** What the parameter picker is open for: the animation that moves parameters or a macro. */
  let mapping: { type: "device"; id: number } | { type: "macro"; name: string } | undefined =
    $state();

  const mappingSource = $derived.by(() => {
    const m = mapping;
    return m?.type === "device" ? chain.devices.find((d) => d.id === m.id) : undefined;
  });
  const mappingMacro = $derived.by(() => {
    const m = mapping;
    return m?.type === "macro" ? chain.macros.find((x) => x.name === m.name) : undefined;
  });
  const pickerKeys = $derived(
    mappingSource
      ? mappingSource.modulations.map((m) => paramKey(m.target, m.param))
      : (mappingMacro?.mappings.map((m) => paramKey(m.device, m.param)) ?? []),
  );

  // @req FR-483, FR-485, FR-549, FR-554
  function applyMapping(keys: string[]) {
    const source = mappingSource;
    const macro = mappingMacro;
    const options = pickDevices(chain, source?.id ?? null).flatMap((d) => d.params);
    const has = (key: string) => keys.includes(key);
    if (source) {
      const messages: ClientMessage[] = [];
      for (const m of source.modulations) {
        if (!has(paramKey(m.target, m.param))) {
          messages.push(modulationMessage(name, source.id, m.target, m.param, null));
        }
      }
      for (const key of keys) {
        const p = options.find((o) => o.key === key);
        if (!p || source.modulations.some((m) => paramKey(m.target, m.param) === key)) continue;
        const loop = loopPath(chain, source.id, p.device);
        if (loop) {
          refused = `This mapping would make a loop: ${loop.join(" → ")}.`;
          mapping = undefined;
          return;
        }
        const limit = limitError(chain, "mapping", source.id);
        if (limit) {
          refused = limit;
          mapping = undefined;
          return;
        }
        messages.push(modulationMessage(name, source.id, p.device, p.param, 30));
      }
      if (messages.length > 0) change(`Mapped ${source.name}`, ...messages);
    } else if (macro) {
      const messages: ClientMessage[] = [];
      for (const m of macro.mappings) {
        if (!has(paramKey(m.device, m.param))) {
          messages.push({
            type: "MapMacro",
            column: name,
            name: macro.name,
            mapping: m,
            remove: true,
          });
        }
      }
      for (const key of keys) {
        const p = options.find((o) => o.key === key);
        if (!p || macro.mappings.some((m) => paramKey(m.device, m.param) === key)) continue;
        messages.push({
          type: "MapMacro",
          column: name,
          name: macro.name,
          mapping: { device: p.device, param: p.param, low: p.min, high: p.max },
          remove: false,
        });
      }
      if (messages.length > 0) change(`Mapped macro ${macro.name}`, ...messages);
    }
    mapping = undefined;
  }

  // @req FR-484
  function unmap(source: number, target: number, param: Param) {
    change("Removed a modulation", modulationMessage(name, source, target, param, null));
  }

  // @req FR-484
  function setAmount(source: number, target: number, param: Param, amount: number) {
    change("Changed a modulation", modulationMessage(name, source, target, param, amount));
  }

  // ---- macros (FR-485 to FR-487) -----------------------------------------
  let macroName = $state("");

  // @req FR-485, FR-554
  function addMacro() {
    const limit = limitError(chain, "macro");
    if (limit) {
      refused = limit;
      return;
    }
    const macro = macroName.trim() || `Macro ${chain.macros.length + 1}`;
    change(`Added macro ${macro}`, { type: "AddMacro", column: name, name: macro });
    macroName = "";
  }

  // ---- expression device (FR-490 to FR-499) --------------------------------
  // The text being typed is checked at once; it is sent a moment after the
  // last key and when the field loses focus, so that one change is one step
  // of Undo.
  let drafts: Record<number, string> = $state({});
  let draftTimer: ReturnType<typeof setTimeout> | undefined;

  function formulaText(device: Device): string {
    if (device.kind.type !== "Expression") return "";
    return drafts[device.id] ?? device.kind.formula;
  }

  // @req FR-494, FR-495
  function commitFormula(device: Device) {
    if (draftTimer) clearTimeout(draftTimer);
    const text = drafts[device.id];
    if (text === undefined || device.kind.type !== "Expression") return;
    if (text !== device.kind.formula) update(withFormula(device, text), "Changed the formula");
  }

  function typeFormula(device: Device, text: string) {
    drafts[device.id] = text;
    if (draftTimer) clearTimeout(draftTimer);
    draftTimer = setTimeout(() => commitFormula(device), 500);
  }

  // @req FR-497
  function plotOf(device: Device) {
    if (device.kind.type !== "Expression") return undefined;
    return formulaPlot(
      runningFormula({ formula: formulaText(device), last_valid: device.kind.last_valid }),
      fixtureCount,
      bpm,
      64,
      0.5,
    );
  }

  /** The runs of points of one plot line that are numbers; a gap where the
   * formula gives none (FR-496). */
  function runs(points: (number | null)[]): string[] {
    const out: string[] = [];
    let current: string[] = [];
    points.forEach((v, k) => {
      if (v === null) {
        if (current.length > 1) out.push(current.join(" "));
        current = [];
      } else {
        const x = (k / Math.max(1, points.length - 1)) * W;
        current.push(`${x.toFixed(1)},${(H - v * H).toFixed(1)}`);
      }
    });
    if (current.length > 1) out.push(current.join(" "));
    return out;
  }

  // ---- previews -----------------------------------------------------------
  const W = 246;
  const H = 84;
  /** The width and height of the result plot. */
  const RW = 660;
  const RH = 176;
  function polyline(points: [number, number][], xMax: number, yMax: number): string {
    return points
      .map(([x, y]) => `${((x / xMax) * W).toFixed(1)},${(H - (y / yMax) * H).toFixed(1)}`)
      .join(" ");
  }

  const attributes = $derived([
    ...new Set(chain.devices.flatMap((d) => d.acts_on.flatMap((t) => targetAttributes(t)))),
  ] as Attribute[]);
  let resultAttribute: Attribute | "" = $state("");
  const shownAttribute = $derived(
    (resultAttribute && attributes.includes(resultAttribute) ? resultAttribute : attributes[0]) as
      Attribute | undefined,
  );
  // @req FR-488
  const result = $derived(
    shownAttribute
      ? chainResult(show, name, shownAttribute, beatNow(session, bpm, now))
      : undefined,
  );

  function targetAttributes(target: ChainTarget): Attribute[] {
    if (target.type === "Channel") return [target.attribute];
    if (target.type === "GroupChannel") {
      const channel = show.group_channels
        ?.find((g) => g.group === name)
        ?.channels.find((c) => c.name === target.channel);
      return channel?.attribute ? [channel.attribute] : [];
    }
    return ["Pan", "Tilt"];
  }

  /** What a target moves, raw channels by the name of the fixture definition. */
  // @req FR-714
  function targetNames(target: ChainTarget): string[] {
    if (target.type === "Channel") return [channelName(show, target.fixture, target.attribute)];
    if (target.type === "GroupChannel") {
      const channel = show.group_channels
        ?.find((g) => g.group === name)
        ?.channels.find((c) => c.name === target.channel);
      if (channel?.label) return [channel.label];
    }
    return targetAttributes(target);
  }

  // ---- the board's cards -----------------------------------------------------
  /** The line under the name of a device: its kind and what it acts on or moves. */
  function kindText(device: Device): string {
    const kind = kindLabel(device);
    if (device.acts_on.length > 0) {
      const attrs = [...new Set(device.acts_on.flatMap((t) => targetNames(t)))];
      return `${kind} · on ${attrs.join(", ")}`;
    }
    if (device.modulations.length > 0) {
      const what = device.modulations.map((m) => {
        const target = chain.devices.find((d) => d.id === m.target);
        return `${target?.name ?? "?"} ${paramLabel(target, m.param).toLowerCase()}`;
      });
      return `${kind} · modulates ${what.join(", ")}`;
    }
    return `${kind} · not mapped`;
  }

  /** The macros that set `param` of `device` (the lines "◉ macro Speed"). */
  function macrosOf(device: Device, param: string) {
    return chain.macros.filter((m) =>
      m.mappings.some((x) => x.device === device.id && x.param === param),
    );
  }

  // @req FR-484
  function unmapMacro(macroName: string, device: Device, param: string) {
    const macro = chain.macros.find((m) => m.name === macroName);
    const mapping = macro?.mappings.find((x) => x.device === device.id && x.param === param);
    if (!macro || !mapping) return;
    change(`Removed a mapping of ${macro.name}`, {
      type: "MapMacro",
      column: name,
      name: macro.name,
      mapping,
      remove: true,
    });
  }

  function setControl(device: Device, control: ParamControl, event: Event) {
    const raw = Number((event.target as HTMLInputElement).value);
    if (control.param === "Speed" && "Beats" in device.speed) {
      update({ ...device, speed: { Beats: BEAT_STEPS[raw] ?? 2 } });
    } else {
      update(withParam(device, control.param, raw));
    }
  }

  const FCOL = LINE_COLOURS;

  const SECTION_COLOURS: Record<string, string> = {
    Animations: KIND_COLOURS.animation,
    Movements: KIND_COLOURS.movement,
    Effects: KIND_COLOURS.effect,
    Scripts: KIND_COLOURS.script,
  };

  function previewLabel(device: Device): string {
    switch (device.kind.type) {
      case "Animation":
        return "Shape over two cycles";
      case "Movement":
        return "Path of the movement";
      case "Expression":
        return "Formula over 2 bars, one line per fixture";
      case "Effect":
        return "How the effect changes a value";
    }
  }
</script>

<svelte:window onkeydown={onkey} />

<section class={["board-root", "chains", { compact }]} aria-label="Device chain">
  {#if columns.length === 0}
    <p class="empty">No columns yet: create a group or a free column on the Session page.</p>
  {:else}
    {#if !compact}
      <!-- @req FR-462, FR-546 -->
      <aside class="browser" aria-label="Device browser">
        <div class="bhint">
          Click a device to add it to the end of the chain of <strong>{name}</strong>.
        </div>
        <div class="blist">
          {#each BROWSER as section (section.section)}
            <div class="bsec">{section.section.toUpperCase()}</div>
            {#each section.items as item (item.label)}
              <button
                type="button"
                class="bitem"
                disabled={!item.available || !item.kind}
                title={item.available ? `Add ${item.label}` : "Comes with a later version"}
                onclick={() => item.kind && add(item.label, item.kind)}
              >
                <svg
                  width="16"
                  height="16"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke={SECTION_COLOURS[section.section] ?? "#a0a8b4"}
                  stroke-width="2.2"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                  aria-hidden="true"
                >
                  <path d={BROWSER_ICONS[item.label] ?? ""}></path>
                </svg>
                {item.label}<span class="plus">+</span>
              </button>
            {/each}
          {/each}
          <div class="bsec">PRESETS</div>
          {#each session.presets ?? [] as preset (preset.name)}
            <button
              type="button"
              class="bitem"
              onclick={() =>
                change(`Added preset ${preset.name}`, addPresetMessage(name, preset.name))}
            >
              {preset.name}<span class="plus">+</span>
            </button>
          {:else}
            <span class="bnone">No saved chains yet.</span>
          {/each}
          <form
            class="save"
            onsubmit={(e) => {
              e.preventDefault();
              savePreset();
            }}
          >
            <input aria-label="Preset name" placeholder="Save chain as…" bind:value={presetName} />
            <button type="submit" disabled={!presetName.trim()}>Save</button>
          </form>
        </div>
      </aside>
    {/if}

    <div class="mainc">
      {#if !compact}
        <!-- @req FR-460 -->
        <div class="coltabs">
          <div role="tablist" aria-label="Columns" class="tabs">
            {#each columns as c (c.name)}
              <button
                type="button"
                role="tab"
                aria-selected={c.name === name}
                onclick={() => (column = c.name)}
              >
                <span class="sq" style={`background: ${groupColour(show, c.name)}`}></span>{c.name}
              </button>
            {/each}
          </div>
          <div class="grow"></div>
          <span class="plays">
            What plays: <strong>{current?.playing ?? "nothing"}</strong> · from the Session page
          </span>
        </div>
      {/if}

      {#if refused}
        <p class="note bad" role="alert">
          {refused}
          <button type="button" onclick={() => (refused = "")}>OK</button>
        </p>
      {/if}
      {#if notice}
        <p class="note" role="status">
          {notice}
          <button type="button" onclick={() => (notice = "")}>OK</button>
        </p>
      {/if}
      {#if undoLabel}
        <!-- @req FR-547 -->
        <p class="note" role="status">
          {undoLabel}
          <button type="button" onclick={undo}>Undo</button>
        </p>
      {/if}

      <!-- @req FR-461, FR-467, FR-468 -->
      <div class="chainrow" aria-label="Chain of {name}">
        <div class="endcard in">
          <span class="tag">IN</span>
          <strong>{current?.playing ?? "nothing plays"}</strong>
          <span class="txt">the clip launched in this column gives the starting values</span>
        </div>
        {#each chain.devices as device, index (device.id)}
          {const join = $derived(joinLabel(chain, index))}
          {const colour = $derived(deviceColour(device))}
          {const controls = $derived(parameters(device).filter((p) => !p.more))}
          <div class="arrow">
            <span class="ar">→</span>
            <span class={["join", { amber: join === "replaces", off: join === "off" }]}>
              {join}
            </span>
          </div>
          <section class={["dcard", { off: !device.on }]} aria-label={device.name}>
            <div class="dhead">
              <!-- @req FR-464 -->
              <button
                type="button"
                class={["pwr", { on: device.on }]}
                aria-pressed={device.on}
                aria-label={`Turn ${device.name} on or off`}
                onclick={() => toggle(device)}
              >
                ⏻
              </button>
              <svg
                width="16"
                height="16"
                viewBox="0 0 24 24"
                fill="none"
                stroke={colour}
                stroke-width="2.2"
                stroke-linecap="round"
                stroke-linejoin="round"
                aria-hidden="true"
              >
                <path d={deviceIcon(device)}></path>
              </svg>
              <div class="dname">
                <strong>{device.name}</strong>
                <span>{kindText(device)}</span>
              </div>
              <!-- @req FR-465, FR-466 -->
              <button
                type="button"
                class="ib"
                aria-label="Move left"
                onclick={() => move(device, -1)}
              >
                ◀
              </button>
              <button
                type="button"
                class="ib"
                aria-label="Move right"
                onclick={() => move(device, 1)}
              >
                ▶
              </button>
              <button
                type="button"
                class="ib"
                aria-label={`Remove ${device.name}`}
                onclick={() => remove(device)}
              >
                ×
              </button>
            </div>
            <div class="dbody">
              {#if flashWarning(device, bpm)}
                <!-- @req FR-043 -->
                <p class="warn" role="alert">
                  Flashes faster than 3 times per second can cause seizures in people with
                  photosensitive epilepsy.
                </p>
              {/if}
              <svg
                class="preview"
                width="246"
                height="84"
                viewBox={device.kind.type === "Movement" ? "0 0 100 100" : `0 0 ${W} ${H}`}
                role="img"
                aria-label={previewLabel(device)}
              >
                {#if device.kind.type === "Animation"}
                  <!-- @req FR-469 -->
                  <path d={`M0 ${H / 2}H${W}`} class="mid" />
                  <polyline
                    points={polyline(shapePoints(device), 2, 1)}
                    class="shape"
                    style:stroke={colour}
                  />
                  {#each fixtureDots(device, phases.get(device.id) ?? 0, fixtureCount) as dot, i (i)}
                    <circle
                      cx={dot.x * (W / 2)}
                      cy={H - dot.y * H}
                      r="4.5"
                      class="dot"
                      style:fill={FCOL[i % 4]}
                    />
                  {/each}
                {:else if device.kind.type === "Movement"}
                  <!-- @req FR-470 -->
                  <polygon
                    points={movementPath(device.kind.figure, device.depth)
                      .map(([p, t]) => `${p},${100 - t}`)
                      .join(" ")}
                    class="shape"
                    style:stroke={colour}
                  />
                  {#each movementDots(device, phases.get(device.id) ?? 0, fixtureCount) as [p, t], i (i)}
                    <circle cx={p} cy={100 - t} r="3" class="dot" style:fill={FCOL[i % 4]} />
                  {/each}
                {:else if device.kind.type === "Expression"}
                  <!-- @req FR-497 -->
                  <path d={`M0 ${H / 2}H${W}`} class="mid" />
                  {#each plotOf(device)?.lines ?? [] as points, i (i)}
                    {#each runs(points) as line (line)}
                      <polyline points={line} class="line" style:stroke={FCOL[i % FCOL.length]} />
                    {/each}
                  {/each}
                {:else}
                  <!-- @req FR-471 -->
                  {const preview = $derived(effectPreview(device))}
                  {#if preview.type === "transfer"}
                    <polyline
                      points={polyline(
                        [
                          [0, 0],
                          [100, 100],
                        ],
                        100,
                        100,
                      )}
                      class="unchanged"
                    />
                    <polyline
                      points={polyline(preview.points, 100, 100)}
                      class="shape"
                      style:stroke={colour}
                    />
                  {:else}
                    {const span = $derived(preview.points.at(-1)?.[0] || 1)}
                    <polyline points={polyline(preview.input, span, 100)} class="unchanged" />
                    <polyline
                      points={polyline(preview.points, span, 100)}
                      class="shape"
                      style:stroke={colour}
                    />
                  {/if}
                {/if}
              </svg>

              {#if device.kind.type === "Expression"}
                <!-- @req FR-490, FR-494, FR-495 -->
                {const text = $derived(formulaText(device))}
                {const message = $derived(formulaError(text))}
                <label class="formula">
                  Formula (result 0 … 1)
                  <textarea
                    class="mono"
                    rows="3"
                    spellcheck="false"
                    maxlength="256"
                    aria-invalid={message !== ""}
                    aria-describedby={`formula-message-${device.id}`}
                    value={text}
                    style:border-color={message ? "#8a2e2e" : ""}
                    oninput={(e) => typeFormula(device, (e.target as HTMLTextAreaElement).value)}
                    onblur={() => commitFormula(device)}></textarea>
                </label>
                <span
                  id={`formula-message-${device.id}`}
                  class={["fmsg", { error: message !== "" }]}
                  role={message ? "alert" : "status"}
                >
                  {#if message}{message} The last valid formula keeps running.{:else}OK · only
                    numbers, these names and functions: no files, no network{/if}
                </span>
                <span class="fhint">
                  t seconds · beat · i fixture 0…n-1 · n fixtures · value from the left 0…1 · sin
                  cos abs min max floor sqrt pow clamp noise · PI TAU · ^ power
                </span>
              {/if}

              <!-- @req FR-473, FR-484 -->
              {#each controls as control (control.param)}
                {const value = $derived(paramValue(device, control.param))}
                {const mods = $derived(
                  control.param === "FadeIn" || control.param === "FadeOut"
                    ? []
                    : modulationsOf(chain, device.id, control.param),
                )}
                {const live = $derived(
                  mods.length > 0
                    ? modulatedNow(chain, device, control.param as Param, phases)
                    : value,
                )}
                <div class="param">
                  <div class="prow">
                    <span class="plabel">{control.label}</span>
                    <span
                      class="mono pval"
                      style:color={mods.length > 0 && Math.round(live) !== Math.round(value)
                        ? "#7fd8a8"
                        : ""}
                    >
                      {paramText(device, control, live)}
                    </span>
                  </div>
                  {#if control.param === "Speed" && "Beats" in device.speed}
                    <input
                      type="range"
                      min="0"
                      max={BEAT_STEPS.length - 1}
                      step="1"
                      aria-label={control.label}
                      style:accent-color={colour}
                      style:--fader-fill={colour}
                      value={Math.max(0, BEAT_STEPS.indexOf(device.speed.Beats))}
                      onchange={(e) => setControl(device, control, e)}
                    />
                  {:else}
                    <input
                      type="range"
                      min={control.min}
                      max={control.max}
                      step={control.step}
                      aria-label={control.label}
                      style:accent-color={colour}
                      style:--fader-fill={colour}
                      {value}
                      onchange={(e) => setControl(device, control, e)}
                    />
                  {/if}
                  {#each mods as mod (mod.source)}
                    <span class="mline mod">
                      {mod.label}
                      <input
                        type="number"
                        class="amount"
                        min="-100"
                        max="100"
                        step="5"
                        aria-label="Amount"
                        value={mod.amount}
                        onchange={(e) =>
                          setAmount(
                            mod.source,
                            device.id,
                            control.param as Param,
                            Number((e.target as HTMLInputElement).value),
                          )}
                      />
                      <button
                        type="button"
                        class="rm"
                        aria-label="Remove the modulation"
                        onclick={() => unmap(mod.source, device.id, control.param as Param)}
                      >
                        ×
                      </button>
                    </span>
                  {/each}
                  {#each macrosOf(device, control.param) as macro (macro.name)}
                    <span class="mline mac">
                      ◉ macro {macro.name}
                      <button
                        type="button"
                        class="rm"
                        aria-label={`Remove the mapping of ${macro.name}`}
                        onclick={() => unmapMacro(macro.name, device, control.param)}
                      >
                        ×
                      </button>
                    </span>
                  {/each}
                </div>
              {/each}

              <!-- @req FR-474, FR-475, FR-550 -->
              <div class="acts">
                <span class="k">Acts on</span>
                <span class={["atext", { none: device.acts_on.length === 0 }]}>
                  {#if device.acts_on.length > 0}
                    {describe(device, chain, show, name)}
                  {:else if device.kind.type === "Animation"}
                    nothing: only modulates other parameters
                  {:else}
                    nothing yet
                  {/if}
                </span>
                <button type="button" class="dashed" onclick={() => openPicker(device)}>
                  Choose group channels, channels…
                </button>
              </div>

              {#if offersLayer(device)}
                <!-- @req FR-478 -->
                <div class="mode" role="group" aria-label="Mode">
                  <button
                    type="button"
                    aria-pressed={device.layer === "Relative"}
                    title="Moves the value from the left up and down"
                    onclick={() => update({ ...device, layer: "Relative" })}
                  >
                    Adds
                  </button>
                  <button
                    type="button"
                    aria-pressed={device.layer === "Absolute"}
                    title="Ignores what comes from the left"
                    onclick={() => update({ ...device, layer: "Absolute" })}
                  >
                    Replaces
                  </button>
                </div>
              {/if}

              {#if device.kind.type === "Animation"}
                <!-- @req FR-483 -->
                <button
                  type="button"
                  class="mapbtn"
                  title="Modulate a parameter of another device"
                  onclick={() => (mapping = { type: "device", id: device.id })}
                >
                  Map to parameters{device.modulations.length > 0
                    ? ` (${device.modulations.length})`
                    : ""}…
                </button>
              {/if}

              <details class="more">
                <summary>more</summary>
                {#if device.kind.type === "Animation" || device.kind.type === "Movement"}
                  <!-- @req FR-472 -->
                  <div class="mrow" role="group" aria-label="Speed in">
                    <span class="k">Speed in</span>
                    <button
                      type="button"
                      aria-pressed={"Beats" in device.speed}
                      onclick={() => update({ ...device, speed: { Beats: 2 } })}
                    >
                      Beats
                    </button>
                    <button
                      type="button"
                      aria-pressed={"Seconds" in device.speed}
                      onclick={() => update({ ...device, speed: { Seconds: 2 } })}
                    >
                      Seconds
                    </button>
                  </div>
                  <label class="mrow">
                    <span class="k">Order</span>
                    <select
                      value={device.order}
                      onchange={(e) =>
                        update({
                          ...device,
                          order: (e.target as HTMLSelectElement).value as Device["order"],
                        })}
                    >
                      <option value="Forward">Forward</option>
                      <option value="Reverse">Reverse</option>
                      <option value="CentreOut">Centre out</option>
                      <option value="OutsideIn">Outside in</option>
                      <option value="Mirrored">Mirrored</option>
                      <option value="Random">Random</option>
                    </select>
                  </label>
                {/if}
                {#if device.kind.type === "Effect" && device.kind.effect === "Curve"}
                  <label class="mrow">
                    <span class="k">Curve</span>
                    <select
                      value={device.curve}
                      onchange={(e) =>
                        update({
                          ...device,
                          curve: (e.target as HTMLSelectElement).value as Device["curve"],
                        })}
                    >
                      <option value="SCurve">S-curve</option>
                      <option value="Square">Square</option>
                      <option value="Root">Root</option>
                    </select>
                  </label>
                {/if}
                {#each parameters(device).filter((p) => p.more) as control (control.param)}
                  <label class="mrow">
                    <span class="k">{control.label}</span>
                    <input
                      type="number"
                      min={control.min}
                      max={control.max}
                      step={control.step}
                      value={paramValue(device, control.param)}
                      onchange={(e) =>
                        update(
                          withParam(
                            device,
                            control.param,
                            Number((e.target as HTMLInputElement).value),
                          ),
                        )}
                    />
                    <span class="unit">{control.unit}</span>
                  </label>
                {/each}
                <!-- @req FR-548 -->
                <div class="mrow actions2">
                  <button type="button" onclick={() => (clipboard = cloneData(device))}>
                    Copy
                  </button>
                  <button type="button" disabled={!clipboard} onclick={() => paste(device)}>
                    Paste
                  </button>
                  <button type="button" onclick={() => duplicate(device)}>Duplicate</button>
                </div>
                {#if clipboard}
                  <fieldset class="pastewhat">
                    <legend>Paste from {clipboard.name}</legend>
                    {#each SETTINGS as setting (setting.value)}
                      <label class="chk">
                        <input type="checkbox" value={setting.value} bind:group={chosen} />
                        {setting.label}
                      </label>
                    {/each}
                  </fieldset>
                {/if}
              </details>
            </div>
          </section>
        {/each}
        <div class="arrow"><span class="ar">→</span></div>
        <div class="endcard out">
          <span class="tag blue">OUT</span>
          <span class="txt">group channels of {name} → fixtures</span>
          {#if onflow}
            <button type="button" class="link" onclick={onflow}>Signal flow</button>
          {/if}
        </div>
        {#if chain.devices.length === 0}
          <p class="empty padl">Add a device from the browser to start the chain of {name}.</p>
        {/if}
      </div>

      {#if result && shownAttribute}
        <!-- @req FR-488 -->
        <section class="result" aria-label="Result">
          <div class="rside">
            <strong>Result</strong>
            <span class="txt">What the whole chain sends, last 2 bars, one line per fixture.</span>
            <div class="attrs" role="group" aria-label="Attribute">
              {#each attributes as attribute (attribute)}
                <button
                  type="button"
                  aria-pressed={attribute === shownAttribute}
                  onclick={() => (resultAttribute = attribute)}
                >
                  {attribute}
                </button>
              {/each}
            </div>
          </div>
          <svg
            class="rplot"
            width={RW}
            height={RH}
            viewBox="0 0 {RW} {RH}"
            role="img"
            aria-label="Output of the chain over the last two bars"
          >
            <path d={`M0 8H${RW}M0 ${RH / 2}H${RW}M0 ${RH - 8}H${RW}`} class="rgrid" />
            {#each result.bars as bar (bar)}
              <path d={`M${bar * RW} 0V${RH}`} class={["rbar", { major: bar === 0.5 }]} />
            {/each}
            {#each result.fixtures as line, i (line.name)}
              <polyline
                points={line.points
                  .map(
                    (v, k) =>
                      `${((k / (line.points.length - 1)) * RW).toFixed(1)},${(RH - 8 - (v / 100) * (RH - 16)).toFixed(1)}`,
                  )
                  .join(" ")}
                class="rline"
                style:stroke={FCOL[i % FCOL.length]}
              />
            {/each}
          </svg>
          <div class="meters">
            {#each result.fixtures as line, i (line.name)}
              <div class="meter">
                <span class="mono mv">{Math.round(line.now)}%</span>
                <div class="mbar">
                  <span
                    style={`height: ${Math.round(line.now)}%; background: ${FCOL[i % FCOL.length]}`}
                  ></span>
                </div>
                <span class="mname">{line.name}</span>
              </div>
            {/each}
          </div>
        </section>
      {/if}
    </div>

    <!-- @req FR-485, FR-486, FR-487 -->
    <aside class="macros" aria-label="Macros of {name}">
      <strong>Macros · {name}</strong>
      <span class="txt">
        One knob sets several parameters at once. A Live control can drive a macro.
      </span>
      {#each chain.macros as macro (macro.name)}
        {const drivers = $derived(macroDrivers(show, name, macro.name))}
        <div class="macro">
          <div class="mhead">
            <strong>{macro.name}</strong>
            <span class="mono mval">{Math.round(macro.value)}</span>
          </div>
          <input
            type="range"
            min="0"
            max="100"
            value={macro.value}
            aria-label={`Macro ${macro.name}`}
            oninput={(e) =>
              send(setMacroMessage(name, macro.name, Number((e.target as HTMLInputElement).value)))}
          />
          <span class="txt">
            {macro.mappings.length === 0 ? "Not mapped yet" : `Sets ${macroLabel(macro, chain)}`}
          </span>
          {#if drivers.length > 0}
            <span class="drive">Driven by {drivers.join(", ")}</span>
          {/if}
          <button
            type="button"
            class="mapbtn"
            onclick={() => (mapping = { type: "macro", name: macro.name })}
          >
            Map parameters{macro.mappings.length > 0 ? ` (${macro.mappings.length})` : ""}…
          </button>
          <button
            type="button"
            class="rmmacro"
            onclick={() =>
              change(`Removed macro ${macro.name}`, {
                type: "RemoveMacro",
                column: name,
                name: macro.name,
              })}
          >
            Remove macro
          </button>
        </div>
      {/each}
      <form
        class="save"
        onsubmit={(e) => {
          e.preventDefault();
          addMacro();
        }}
      >
        <input aria-label="Macro name" placeholder="New macro" bind:value={macroName} />
        <button type="submit">Add macro</button>
      </form>
    </aside>
  {/if}
</section>

{#if picking}
  <!-- @req FR-474, FR-475, FR-550 -->
  <TargetPicker
    {show}
    chosen={targetsToLinks(picking.acts_on, show, name)}
    title={`${picking.name} acts on`}
    onapply={applyPicker}
    onclose={() => (picking = undefined)}
  />
{/if}

{#if mapping && (mappingSource || mappingMacro)}
  <!-- @req FR-483, FR-485 -->
  <ParamPicker
    title={mappingSource
      ? `Parameters that ${mappingSource.name} moves`
      : `Parameters that macro ${mappingMacro?.name ?? ""} sets`}
    hint={mappingSource
      ? "Each ticked parameter swings around its own setting, ± 30 % to start (change it on the device)."
      : "The macro sets each ticked parameter within its range."}
    devices={pickDevices(chain, mappingSource?.id ?? null)}
    chosen={pickerKeys}
    onapply={applyMapping}
    onclose={() => (mapping = undefined)}
  />
{/if}

<style>
  .chains {
    min-height: 0;
  }
  .chains.compact {
    flex-direction: column;
    overflow: auto;
    background: transparent;
  }
  .padl {
    padding: 20px;
  }
  .browser {
    width: 220px;
    flex-shrink: 0;
    border-right: 1px solid var(--b-line);
    background: var(--b-panel);
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .bhint {
    padding: 12px 12px 6px;
    font-size: 12px;
    color: var(--b-muted);
    line-height: 1.4;
  }
  .bhint strong {
    color: var(--b-text);
  }
  .blist {
    flex: 1;
    overflow: auto;
    padding: 0 8px 12px;
  }
  .bsec {
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.06em;
    color: var(--b-muted);
    padding: 10px 6px 4px;
  }
  .bitem {
    width: 100%;
    min-height: 0;
    height: 38px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--b-text);
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 8px;
    padding: 0 8px;
    font-size: 13px;
    font-weight: 400;
    text-align: left;
  }
  .bitem:hover:not(:disabled) {
    background: var(--b-card);
  }
  .plus {
    margin-left: auto;
    font-size: 16px;
    color: var(--b-dim);
  }
  .bnone {
    font-size: 12px;
    color: var(--b-muted);
    padding: 0 6px;
  }
  .save {
    display: flex;
    gap: 4px;
    margin-top: 6px;
    align-items: center;
  }
  .save input {
    min-width: 0;
    flex: 1;
    height: 34px;
    border-radius: 6px;
    border: 1px solid var(--b-line-2);
    background: var(--b-bg);
    color: var(--b-text);
    font-size: 12px;
  }
  .save button {
    min-height: 0;
    height: 34px;
    border-radius: 6px;
    border: 1px solid var(--b-line-2);
    background: var(--b-card);
    color: var(--b-text);
    font-size: 12px;
    padding: 0 10px;
  }
  .mainc {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .coltabs {
    height: 52px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 12px;
    border-bottom: 1px solid var(--b-line);
  }
  .tabs {
    display: flex;
    gap: 6px;
  }
  .tabs button {
    min-height: 0;
    height: 38px;
    padding: 0 14px;
    border-radius: 8px;
    border: 1px solid var(--b-line-2);
    background: var(--b-card);
    color: var(--b-text);
    font-size: 13px;
    font-weight: 600;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .tabs button[aria-selected="true"] {
    border-color: var(--b-blue);
    background: var(--b-sel);
  }
  .sq {
    width: 9px;
    height: 9px;
    border-radius: 2px;
    flex-shrink: 0;
  }
  .grow {
    flex: 1;
  }
  .plays {
    font-size: 12px;
    color: var(--b-muted);
    white-space: nowrap;
  }
  .plays strong {
    color: var(--b-text);
  }
  .note {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 12px;
    background: var(--b-sel);
    border-bottom: 1px solid #2b4a7a;
    font-size: 13px;
  }
  .note.bad {
    background: #2a1515;
    border-color: #6b2a2a;
    color: var(--b-red-text);
  }
  .note button {
    min-height: 0;
    height: 28px;
    margin-left: auto;
    padding: 0 12px;
    border-radius: 6px;
    border: 1px solid #4c6a96;
    background: transparent;
    color: var(--b-text);
    font-size: 13px;
  }
  .chainrow {
    flex: 1;
    min-height: 0;
    display: flex;
    overflow-x: auto;
    overflow-y: hidden;
    padding: 12px;
    align-items: stretch;
  }
  .compact .chainrow {
    min-height: 420px;
  }
  .endcard {
    flex-shrink: 0;
    border-radius: 10px;
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    box-sizing: border-box;
    border: 1px dashed var(--b-green);
  }
  .endcard.in {
    width: 120px;
  }
  .endcard.out {
    width: 110px;
    border-color: #4c6a96;
  }
  .tag {
    font-size: 11px;
    font-weight: 700;
    color: var(--b-green);
    letter-spacing: 0.06em;
  }
  .tag.blue {
    color: var(--b-link);
  }
  .endcard strong {
    font-size: 13px;
  }
  .txt {
    font-size: 11px;
    color: var(--b-muted);
    line-height: 1.4;
  }
  .link {
    min-height: 0;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--b-link);
    font-size: 12px;
    text-decoration: underline;
    justify-content: flex-start;
  }
  .arrow {
    width: 48px;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
  }
  .ar {
    font-size: 18px;
    color: var(--b-dim);
  }
  .join {
    font-size: 10px;
    font-weight: 700;
    color: var(--b-muted);
    text-align: center;
    line-height: 1.2;
  }
  .join.amber {
    color: var(--b-amber-text);
  }
  .join.off {
    color: var(--b-dim);
  }
  .dcard {
    width: 264px;
    flex-shrink: 0;
    border: 1px solid var(--b-line);
    border-radius: 10px;
    background: var(--b-panel);
    display: flex;
    flex-direction: column;
    min-height: 0;
    margin: 0;
  }
  .dcard.off {
    opacity: 0.55;
  }
  .dhead {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 8px 6px;
    border-bottom: 1px solid var(--b-line-3);
  }
  .pwr {
    min-height: 0;
    width: 28px;
    height: 28px;
    padding: 0;
    border-radius: 6px;
    border: 1px solid var(--b-line-2);
    background: var(--b-card);
    color: var(--b-dim);
    font-size: 13px;
    font-weight: 800;
  }
  .pwr.on {
    background: #1a3a2a;
    color: var(--b-green);
  }
  .dname {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }
  .dname strong {
    font-size: 13px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .dname span {
    font-size: 11px;
    color: var(--b-muted);
  }
  .ib {
    min-height: 0;
    width: 26px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--b-muted);
  }
  .dbody > :global(*) {
    flex-shrink: 0;
  }
  .dbody {
    flex: 1;
    overflow: auto;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .warn {
    margin: 0;
    font-size: 11px;
    color: var(--b-red-text);
  }
  .preview {
    background: var(--b-bg);
    border-radius: 6px;
    flex-shrink: 0;
  }
  .mid {
    stroke: var(--b-line-3);
    stroke-width: 1;
  }
  .shape {
    fill: none;
    stroke-width: 2;
    stroke-linejoin: round;
  }
  .unchanged {
    fill: none;
    stroke: #3a414c;
    stroke-width: 1;
  }
  .line {
    fill: none;
    stroke-width: 1.6;
    stroke-linejoin: round;
  }
  .dot {
    stroke: var(--b-bg);
    stroke-width: 1.5;
  }
  .formula {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--b-muted);
    font-weight: 600;
  }
  .formula textarea {
    resize: vertical;
    padding: 6px 8px;
    border: 1px solid var(--b-line-2);
    border-radius: 6px;
    background: var(--b-bg);
    color: var(--b-text);
    font-size: 12px;
    line-height: 1.4;
  }
  .fmsg {
    font-size: 11px;
    color: #7fd8a8;
    line-height: 1.35;
  }
  .fmsg.error {
    color: var(--b-red-text);
  }
  .fhint {
    font-size: 11px;
    color: var(--b-faint);
    line-height: 1.4;
  }
  .param {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 4px 6px;
    border-radius: 6px;
    border: 1px solid var(--b-line-3);
    background: var(--b-card);
  }
  .prow {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 600;
  }
  .plabel {
    flex: 1;
  }
  .pval {
    font-size: 11px;
    color: var(--b-muted);
  }
  .param input[type="range"] {
    margin: 0;
    height: 20px;
    --fader-knob-across: 20px;
    padding: 0;
  }
  .mline {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
  }
  .mline.mod {
    color: #7fd8a8;
  }
  .mline.mac {
    color: var(--b-amber-text);
  }
  .rm {
    min-height: 0;
    margin-left: auto;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--b-muted);
  }
  .amount {
    width: 54px;
    height: 22px;
    padding: 0 4px;
    margin-left: 4px;
    font-size: 11px;
    background: var(--b-bg);
    color: var(--b-text);
    border: 1px solid var(--b-line-2);
    border-radius: 4px;
  }
  .acts {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .k {
    font-size: 12px;
    color: var(--b-muted);
    font-weight: 600;
  }
  .atext {
    font-size: 12px;
    line-height: 1.35;
  }
  .atext.none {
    color: var(--b-faint);
  }
  .dashed {
    min-height: 0;
    height: 32px;
    border: 1px dashed #4c6a96;
    border-radius: 6px;
    background: var(--b-bg);
    color: var(--b-link);
    font-size: 12px;
    font-weight: 600;
  }
  .mode {
    display: flex;
    gap: 4px;
  }
  .mode button,
  .mrow button {
    flex: 1;
    min-height: 0;
    height: 30px;
    border-radius: 6px;
    border: 1px solid var(--b-line-2);
    background: var(--b-card);
    color: var(--b-muted);
    font-size: 12px;
    font-weight: 600;
  }
  .mode button[aria-pressed="true"],
  .mrow button[aria-pressed="true"] {
    background: var(--b-sel);
    color: var(--b-text);
  }
  .mapbtn {
    min-height: 0;
    height: 32px;
    border-radius: 6px;
    border: 1px solid var(--b-blue);
    background: var(--b-sel);
    color: #b8d4ff;
    font-size: 12px;
    font-weight: 700;
  }
  .more {
    font-size: 12px;
    color: var(--b-muted);
  }
  .more summary {
    cursor: pointer;
    padding: 2px 0;
  }
  .mrow {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 6px;
    margin-top: 6px;
  }
  .mrow .k {
    width: 64px;
    flex-shrink: 0;
  }
  .mrow select,
  .mrow input {
    flex: 1;
    min-width: 0;
    height: 30px;
    background: var(--b-bg);
    color: var(--b-text);
    border: 1px solid var(--b-line-2);
    border-radius: 6px;
    font-size: 12px;
  }
  .unit {
    font-size: 11px;
  }
  .actions2 button {
    color: var(--b-text);
    font-weight: 400;
  }
  .pastewhat {
    margin: 6px 0 0;
    border: 1px solid var(--b-line-2);
    border-radius: 6px;
    display: flex;
    flex-wrap: wrap;
    gap: 4px 10px;
  }
  .chk {
    flex-direction: row;
    align-items: center;
    gap: 4px;
    font-size: 11px;
  }
  .result {
    height: 200px;
    flex-shrink: 0;
    border-top: 1px solid var(--b-line);
    background: var(--b-panel);
    display: flex;
    gap: 16px;
    padding: 10px 12px;
    box-sizing: border-box;
    overflow-x: auto;
    margin: 0;
  }
  .rside {
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: 170px;
    flex-shrink: 0;
  }
  .rside strong {
    font-size: 13px;
  }
  .attrs {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .attrs button {
    min-height: 0;
    height: 28px;
    padding: 0 8px;
    border-radius: 6px;
    border: 1px solid var(--b-line-2);
    background: var(--b-card);
    color: var(--b-muted);
    font-size: 12px;
    font-weight: 600;
  }
  .attrs button[aria-pressed="true"] {
    background: var(--b-sel);
    color: var(--b-text);
  }
  .rplot {
    background: var(--b-bg);
    border-radius: 8px;
    flex-shrink: 0;
  }
  .rgrid {
    stroke: var(--b-line-3);
    stroke-width: 1;
  }
  .rbar {
    stroke: #1a1e25;
    stroke-width: 1;
  }
  .rbar.major {
    stroke: var(--b-line-2);
  }
  .rline {
    fill: none;
    stroke-width: 2;
    stroke-linejoin: round;
  }
  .meters {
    display: flex;
    gap: 10px;
    align-items: flex-end;
  }
  .meter {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    width: 58px;
  }
  .mv {
    font-size: 12px;
    font-weight: 700;
  }
  .mbar {
    width: 16px;
    height: 110px;
    border-radius: 4px;
    background: var(--b-line);
    display: flex;
    align-items: flex-end;
    overflow: hidden;
  }
  .mbar span {
    display: block;
    width: 100%;
  }
  .mname {
    font-size: 11px;
    color: var(--b-muted);
    white-space: nowrap;
  }
  .macros {
    width: 250px;
    flex-shrink: 0;
    border-left: 1px solid var(--b-line);
    background: var(--b-panel);
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    box-sizing: border-box;
    overflow: auto;
  }
  .compact .macros {
    width: auto;
    border-left: 0;
    border-top: 1px solid var(--b-line);
  }
  .macros > strong {
    font-size: 13px;
  }
  .macro {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px;
    border: 1px solid var(--b-line);
    border-radius: 8px;
    background: var(--b-card);
  }
  .mhead {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .mhead strong {
    flex: 1;
    font-size: 13px;
  }
  .mval {
    font-size: 12px;
    color: var(--b-amber);
  }
  .macro input[type="range"] {
    margin: 0;
    accent-color: var(--b-amber);
    --fader-fill: var(--b-amber);
    height: 20px;
    --fader-knob-across: 20px;
    padding: 0;
  }
  .drive {
    font-size: 11px;
    color: #7fd8a8;
    line-height: 1.35;
  }
  .macro .mapbtn {
    height: 28px;
    font-size: 11px;
  }
  .rmmacro {
    min-height: 0;
    height: 24px;
    border: 0;
    background: transparent;
    color: var(--b-muted);
    font-size: 11px;
    text-decoration: underline;
  }
</style>
