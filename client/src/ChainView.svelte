<script lang="ts">
  // The device chain of one Session column (ADR-0061): device browser,
  // chain from the clip through the devices to the fixtures, the selected
  // device with its previews and parameters, the macros and the result of
  // the whole chain. Chains are edited live; Undo takes a change back
  // (FR-547). The server computes the output; this view only draws.
  import type { Attribute } from "./protocol/Attribute";
  import type { Chain } from "./protocol/Chain";
  import type { ChainTarget } from "./protocol/ChainTarget";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { Device } from "./protocol/Device";
  import type { Param } from "./protocol/Param";
  import type { State } from "./protocol/State";
  import {
    BEAT_STEPS,
    BROWSER,
    ChainHistory,
    actsOnNothing,
    actsOnOptions,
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
    normaliseTargets,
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
    speedLabel,
    updateDeviceMessage,
    withFormula,
    withParam,
    type DeviceSetting,
  } from "./lib/chains";
  import { formulaError } from "./lib/expression";
  import { beatNow, columnsOf, sessionOf, tempoOf } from "./lib/session";

  let {
    show,
    send,
    column = $bindable(),
    compact = false,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    /** The column whose chain is shown (FR-460). */
    column: string | undefined;
    /** In place on a Live control or a group channel: no column list (FR-489). */
    compact?: boolean;
  } = $props();

  const columns = $derived(columnsOf(show));
  const current = $derived(columns.find((c) => c.name === column) ?? columns[0]);
  const name = $derived(current?.name ?? "");
  const chain: Chain = $derived(current ? chainOf(show, name) : { devices: [], macros: [] });
  const session = $derived(sessionOf(show));
  const bpm = $derived(tempoOf(show));

  let selectedId: number | undefined = $state();
  const selected = $derived(chain.devices.find((d) => d.id === selectedId) ?? chain.devices[0]);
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
    show.groups.find((g) => g.name === name)?.fixtures.length ??
      Math.max(1, selected?.acts_on.length ?? 1),
  );

  // ---- editing with undo (FR-547) ---------------------------------------
  const history = new ChainHistory();
  let undoLabel = $state("");
  let undoTimer: ReturnType<typeof setTimeout> | undefined;

  function change(label: string, message: ClientMessage) {
    history.record(name, chain, label);
    undoLabel = label;
    if (undoTimer) clearTimeout(undoTimer);
    undoTimer = setTimeout(() => (undoLabel = ""), 8000);
    refused = "";
    send(message);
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
    selectedId = undefined;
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
  let ticked: ChainTarget[] = $state([]);
  let search = $state("");
  const options = $derived(
    picking ? actsOnOptions(show, name, { ...picking, acts_on: ticked }) : undefined,
  );

  function openPicker(device: Device) {
    picking = device;
    ticked = structuredClone(device.acts_on);
    search = "";
  }

  function has(target: ChainTarget) {
    return ticked.some((t) => JSON.stringify(t) === JSON.stringify(target));
  }

  function tick(target: ChainTarget, on: boolean) {
    ticked = on
      ? [...ticked, target]
      : ticked.filter((t) => JSON.stringify(t) !== JSON.stringify(target));
  }

  // @req FR-474, FR-475
  function applyPicker() {
    if (!picking) return;
    const acts_on = normaliseTargets(ticked, show, name);
    update({ ...picking, acts_on }, `Changed what ${picking.name} acts on`);
    picking = undefined;
  }

  // ---- modulation (FR-483, FR-484, FR-549) -------------------------------
  let mapTarget = $state("");
  let mapAmount = $state(30);
  const mappable = $derived(
    selected
      ? chain.devices
          .filter((d) => d.id !== selected.id)
          .flatMap((d) =>
            parameters(d)
              .filter((p) => p.param !== "FadeIn" && p.param !== "FadeOut")
              .map((p) => ({ value: `${d.id}:${p.param}`, label: `${p.label} of ${d.name}` })),
          )
      : [],
  );

  // @req FR-483, FR-549, FR-554
  function mapTo() {
    if (!selected || !mapTarget) return;
    const [id, param] = mapTarget.split(":") as [string, Param];
    const target = Number(id);
    const loop = loopPath(chain, selected.id, target);
    if (loop) {
      refused = `This mapping would make a loop: ${loop.join(" → ")}.`;
      return;
    }
    const existing = selected.modulations.some((m) => m.target === target && m.param === param);
    const limit = existing ? null : limitError(chain, "mapping", selected.id);
    if (limit) {
      refused = limit;
      return;
    }
    change(
      `Mapped ${selected.name}`,
      modulationMessage(name, selected.id, target, param, mapAmount),
    );
    mapTarget = "";
  }

  // @req FR-484
  function unmap(source: number, target: number, param: Param) {
    change("Removed a modulation", modulationMessage(name, source, target, param, null));
  }

  // ---- macros (FR-485 to FR-487) -----------------------------------------
  let macroName = $state("");
  let macroTarget = $state("");
  let macroLow = $state(0);
  let macroHigh = $state(100);
  let macroFor = $state("");

  const macroOptions = $derived(
    chain.devices.flatMap((d) =>
      parameters(d)
        .filter((p) => !p.more)
        .map((p) => ({ value: `${d.id}:${p.param}`, label: `${p.label} of ${d.name}` })),
    ),
  );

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

  // @req FR-485
  function mapMacro(macro: string) {
    if (!macroTarget) return;
    const [id, param] = macroTarget.split(":") as [string, Param];
    change(`Mapped macro ${macro}`, {
      type: "MapMacro",
      column: name,
      name: macro,
      mapping: { device: Number(id), param, low: macroLow, high: macroHigh },
      remove: false,
    });
    macroTarget = "";
    macroFor = "";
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
  const plot = $derived(
    selected?.kind.type === "Expression"
      ? formulaPlot(
          runningFormula({
            formula: formulaText(selected),
            last_valid: selected.kind.last_valid,
          }),
          fixtureCount,
          bpm,
          64,
          0.5,
        )
      : undefined,
  );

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
  const W = 240;
  const H = 96;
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

  const LINE_COLOURS = ["var(--accent)", "var(--ok-line)", "var(--info)", "var(--danger)"];
</script>

<svelte:window onkeydown={onkey} />

<section class={["chain-view", { compact }]} aria-label="Device chain">
  {#if columns.length === 0}
    <p class="hint">No columns yet: create a group or a free column on the Session page.</p>
  {:else}
    {#if !compact}
      <!-- @req FR-460 -->
      <div class="columns" role="tablist" aria-label="Columns">
        {#each columns as c (c.name)}
          <button
            type="button"
            role="tab"
            aria-selected={c.name === name}
            onclick={() => {
              column = c.name;
              selectedId = undefined;
            }}
          >
            {c.name}
            <small>{chainOf(show, c.name).devices.length} devices</small>
          </button>
        {/each}
      </div>
    {/if}

    {#if refused}
      <p class="error" role="alert">
        {refused}
        <button type="button" class="dismiss" onclick={() => (refused = "")}>OK</button>
      </p>
    {/if}
    {#if notice}
      <p class="callout" role="status">
        {notice}
        <button type="button" class="dismiss" onclick={() => (notice = "")}>OK</button>
      </p>
    {/if}
    {#if undoLabel}
      <!-- @req FR-547 -->
      <p class="callout undo" role="status">
        {undoLabel}
        <button type="button" onclick={undo}>Undo</button>
      </p>
    {/if}

    <div class="layout">
      <!-- @req FR-462, FR-546 -->
      <aside class="browser" aria-label="Device browser">
        {#each BROWSER as section (section.section)}
          <h3>{section.section}</h3>
          <div class="items">
            {#each section.items as item (item.label)}
              <button
                type="button"
                disabled={!item.available || !item.kind}
                title={item.available ? `Add ${item.label}` : "Comes with a later version"}
                onclick={() => item.kind && add(item.label, item.kind)}
              >
                {item.label}
              </button>
            {/each}
          </div>
        {/each}
        <h3>Presets</h3>
        <div class="items">
          {#each session.presets ?? [] as preset (preset.name)}
            <button
              type="button"
              onclick={() =>
                change(`Added preset ${preset.name}`, addPresetMessage(name, preset.name))}
            >
              {preset.name}
            </button>
          {:else}
            <span class="hint">No saved chains yet.</span>
          {/each}
        </div>
        <form
          class="save"
          onsubmit={(e) => {
            e.preventDefault();
            savePreset();
          }}
        >
          <label>
            <span class="visually-hidden">Preset name</span>
            <input placeholder="Save chain as…" bind:value={presetName} />
          </label>
          <button type="submit" disabled={!presetName.trim()}>Save</button>
        </form>
      </aside>

      <div class="main">
        <!-- @req FR-461, FR-467, FR-468 -->
        <div class="strip" aria-label="Chain of {name}">
          <div class="card clip-slot">
            <small>Clip · from the Session page</small>
            <strong>{current?.playing ?? "nothing plays"}</strong>
          </div>
          {#each chain.devices as device, index (device.id)}
            <span class={["join", { off: !device.on }]}>{joinLabel(chain, index)} →</span>
            <button
              type="button"
              class={["card", "device", { off: !device.on, selected: selected?.id === device.id }]}
              aria-pressed={selected?.id === device.id}
              onclick={() => (selectedId = device.id)}
            >
              <small>{kindLabel(device)}</small>
              <strong>{device.name}</strong>
              <span class="what">{actsOnNothing(device) ?? describe(device, chain, show)}</span>
            </button>
          {/each}
          <span class="join">→</span>
          <div class="card output">
            <small>Output</small>
            <strong>{name}</strong>
            <span class="what">
              {show.groups.find((g) => g.name === name)?.fixtures.length ?? 0} fixtures
            </span>
          </div>
        </div>

        {#if selected}
          {const device = $derived(selected)}
          <div class="device-panel" aria-label="Device {device.name}">
            <div class="head">
              <h3>{device.name} <small>{kindLabel(device)}</small></h3>
              <div class="actions">
                <button type="button" aria-pressed={device.on} onclick={() => toggle(device)}>
                  {device.on ? "On" : "Off"}
                </button>
                <button type="button" aria-label="Move left" onclick={() => move(device, -1)}>
                  ←
                </button>
                <button type="button" aria-label="Move right" onclick={() => move(device, 1)}>
                  →
                </button>
                <button type="button" onclick={() => (clipboard = structuredClone(device))}>
                  Copy
                </button>
                <button type="button" disabled={!clipboard} onclick={() => paste(device)}>
                  Paste
                </button>
                <button type="button" onclick={() => duplicate(device)}>Duplicate</button>
                <button type="button" class="danger" onclick={() => remove(device)}>Remove</button>
              </div>
            </div>
            {#if clipboard}
              <fieldset class="paste-what">
                <legend>Paste from {clipboard.name}</legend>
                {#each SETTINGS as setting (setting.value)}
                  <label>
                    <input type="checkbox" value={setting.value} bind:group={chosen} />
                    {setting.label}
                  </label>
                {/each}
              </fieldset>
            {/if}

            {#if flashWarning(device, bpm)}
              <!-- @req FR-043 -->
              <p class="callout warning" role="alert">
                Flashes faster than 3 times per second can cause seizures in people with
                photosensitive epilepsy.
              </p>
            {/if}
            <div class="columns-2">
              <div class="preview">
                {#if device.kind.type === "Animation"}
                  <!-- @req FR-469 -->
                  <svg viewBox="0 0 {W} {H}" role="img" aria-label="Shape over two cycles">
                    <line x1={W / 2} y1="0" x2={W / 2} y2={H} class="grid-line" />
                    <polyline points={polyline(shapePoints(device), 2, 1)} class="shape" />
                    {#each fixtureDots(device, phases.get(device.id) ?? 0, fixtureCount) as dot, i (i)}
                      <circle cx={dot.x * (W / 2)} cy={H - dot.y * H} r="4" class="dot" />
                    {/each}
                  </svg>
                {:else if device.kind.type === "Movement"}
                  <!-- @req FR-470 -->
                  <svg viewBox="0 0 100 100" role="img" aria-label="Path of the movement">
                    <rect x="0" y="0" width="100" height="100" class="frame" />
                    <polygon
                      points={movementPath(device.kind.figure, device.depth)
                        .map(([p, t]) => `${p},${100 - t}`)
                        .join(" ")}
                      class="shape"
                    />
                    {#each movementDots(device, phases.get(device.id) ?? 0, fixtureCount) as [p, t], i (i)}
                      <circle cx={p} cy={100 - t} r="3" class="dot" />
                    {/each}
                  </svg>
                {:else if device.kind.type === "Expression"}
                  <!-- @req FR-497 -->
                  <svg
                    viewBox="0 0 {W} {H}"
                    role="img"
                    aria-label="Formula over 2 bars, one line per fixture"
                  >
                    <line x1={W / 2} y1="0" x2={W / 2} y2={H} class="grid-line" />
                    {#each plot?.lines ?? [] as points, i (i)}
                      {#each runs(points) as line (line)}
                        <polyline
                          points={line}
                          class="line"
                          style:stroke={LINE_COLOURS[i % LINE_COLOURS.length]}
                        />
                      {/each}
                    {/each}
                  </svg>
                  <small>Result 0 to 1 over 2 bars at {bpm} BPM, one line per fixture</small>
                {:else}
                  <!-- @req FR-471 -->
                  {const preview = $derived(effectPreview(device))}
                  <svg viewBox="0 0 {W} {H}" role="img" aria-label="How the effect changes a value">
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
                      <polyline points={polyline(preview.points, 100, 100)} class="shape" />
                    {:else}
                      {const span = $derived(preview.points.at(-1)?.[0] || 1)}
                      <polyline points={polyline(preview.input, span, 100)} class="unchanged" />
                      <polyline points={polyline(preview.points, span, 100)} class="shape" />
                    {/if}
                  </svg>
                {/if}
              </div>

              <div class="settings">
                <!-- @req FR-474, FR-550 -->
                <div class="row">
                  <span class="label">Acts on</span>
                  <button type="button" onclick={() => openPicker(device)}>
                    {device.acts_on.length > 0 ? describe(device, chain, show) : "Choose…"}
                  </button>
                </div>
                {#if device.kind.type === "Expression"}
                  <!-- @req FR-490, FR-494, FR-495 -->
                  {const text = $derived(formulaText(device))}
                  {const message = $derived(formulaError(text))}
                  <label class="formula">
                    <span class="label">Formula</span>
                    <input
                      type="text"
                      class="mono"
                      spellcheck="false"
                      autocomplete="off"
                      maxlength="256"
                      value={text}
                      aria-invalid={message !== ""}
                      aria-describedby="formula-message"
                      oninput={(e) => typeFormula(device, (e.target as HTMLInputElement).value)}
                      onblur={() => commitFormula(device)}
                    />
                  </label>
                  <p
                    id="formula-message"
                    class={["formula-message", { error: message !== "" }]}
                    role={message ? "alert" : undefined}
                  >
                    {#if message}
                      {message} The last valid formula keeps running.
                    {:else}
                      Variables t, beat, i, n, value. Functions sin cos abs min max floor sqrt pow
                      clamp noise. Constants PI TAU.
                    {/if}
                  </p>
                {/if}
                {#if offersLayer(device)}
                  <!-- @req FR-478 -->
                  <div class="row" role="radiogroup" aria-label="Adds or replaces">
                    <span class="label">Mode</span>
                    <button
                      type="button"
                      aria-pressed={device.layer === "Relative"}
                      onclick={() => update({ ...device, layer: "Relative" })}
                    >
                      Adds
                    </button>
                    <button
                      type="button"
                      aria-pressed={device.layer === "Absolute"}
                      onclick={() => update({ ...device, layer: "Absolute" })}
                    >
                      Replaces
                    </button>
                  </div>
                {/if}
                {#if device.kind.type === "Animation" || device.kind.type === "Movement"}
                  <!-- @req FR-472 -->
                  <div class="row">
                    <span class="label">Speed in</span>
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
                    <span class="value">{speedLabel(device.speed)}</span>
                  </div>
                  <div class="row">
                    <span class="label">Order</span>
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
                  </div>
                {/if}
                {#if device.kind.type === "Effect" && device.kind.effect === "Curve"}
                  <div class="row">
                    <span class="label">Curve</span>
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
                  </div>
                {/if}

                <!-- @req FR-473, FR-484 -->
                {#each parameters(device).filter((p) => !p.more) as control (control.param)}
                  {const value = $derived(paramValue(device, control.param))}
                  {const mods = $derived(
                    control.param === "FadeIn" || control.param === "FadeOut"
                      ? []
                      : modulationsOf(chain, device.id, control.param),
                  )}
                  <label class="param">
                    <span class="label">{control.label}</span>
                    {#if control.param === "Speed" && "Beats" in device.speed}
                      <input
                        type="range"
                        min="0"
                        max={BEAT_STEPS.length - 1}
                        step="1"
                        value={Math.max(0, BEAT_STEPS.indexOf(device.speed.Beats))}
                        onchange={(e) =>
                          update({
                            ...device,
                            speed: {
                              Beats: BEAT_STEPS[Number((e.target as HTMLInputElement).value)] ?? 2,
                            },
                          })}
                      />
                    {:else}
                      <input
                        type="range"
                        min={control.min}
                        max={control.max}
                        step={control.step}
                        {value}
                        onchange={(e) =>
                          update(
                            withParam(
                              device,
                              control.param,
                              Number((e.target as HTMLInputElement).value),
                            ),
                          )}
                      />
                    {/if}
                    <span class="value">
                      {control.param === "Speed"
                        ? speedLabel(device.speed)
                        : `${value} ${control.unit}`}
                    </span>
                  </label>
                  {#each mods as mod (mod.source)}
                    {const live = $derived(
                      modulatedNow(chain, device, control.param as Param, phases),
                    )}
                    <div class="modulation">
                      <span>{mod.label}</span>
                      <span class="now">now {live.toFixed(control.step < 1 ? 2 : 0)}</span>
                      <button
                        type="button"
                        aria-label="Remove the modulation"
                        onclick={() => unmap(mod.source, device.id, control.param as Param)}
                      >
                        ×
                      </button>
                    </div>
                  {/each}
                {/each}
                <details>
                  <summary>more</summary>
                  {#each parameters(device).filter((p) => p.more) as control (control.param)}
                    <label class="param">
                      <span class="label">{control.label}</span>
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
                      <span class="value">{control.unit}</span>
                    </label>
                  {/each}
                </details>

                {#if device.kind.type === "Animation"}
                  <!-- @req FR-483 -->
                  <div class="row map">
                    <span class="label">Map to</span>
                    <select bind:value={mapTarget} aria-label="Parameter to modulate">
                      <option value="">Parameter…</option>
                      {#each mappable as option (option.value)}
                        <option value={option.value}>{option.label}</option>
                      {/each}
                    </select>
                    <input
                      type="number"
                      min="-100"
                      max="100"
                      step="5"
                      bind:value={mapAmount}
                      aria-label="Amount"
                    />
                    <button type="button" disabled={!mapTarget} onclick={mapTo}>Map</button>
                  </div>
                  {#each device.modulations as m (`${m.target}:${m.param}`)}
                    {const target = $derived(chain.devices.find((d) => d.id === m.target))}
                    <div class="modulation">
                      <span>
                        → {paramLabel(target, m.param)} of {target?.name} ± {Math.abs(m.amount)} %
                      </span>
                      <button
                        type="button"
                        aria-label="Remove the modulation"
                        onclick={() => unmap(device.id, m.target, m.param)}
                      >
                        ×
                      </button>
                    </div>
                  {/each}
                {/if}
              </div>
            </div>
          </div>
        {:else}
          <p class="hint">Add a device from the browser to start the chain of {name}.</p>
        {/if}

        <!-- @req FR-485, FR-486, FR-487 -->
        <div class="macros" aria-label="Macros of {name}">
          <h3>Macros</h3>
          {#each chain.macros as macro (macro.name)}
            {const drivers = $derived(macroDrivers(show, name, macro.name))}
            <div class="macro">
              <label class="param">
                <span class="label">{macro.name}</span>
                <input
                  type="range"
                  min="0"
                  max="100"
                  value={macro.value}
                  oninput={(e) =>
                    send(
                      setMacroMessage(
                        name,
                        macro.name,
                        Number((e.target as HTMLInputElement).value),
                      ),
                    )}
                />
                <span class="value">{Math.round(macro.value)}</span>
              </label>
              <small>{macroLabel(macro, chain)}</small>
              {#if drivers.length > 0}
                <small class="driver">Driven by {drivers.join(", ")}</small>
              {/if}
              {#if macroFor === macro.name}
                <div class="row map">
                  <select bind:value={macroTarget} aria-label="Parameter of the macro">
                    <option value="">Parameter…</option>
                    {#each macroOptions as option (option.value)}
                      <option value={option.value}>{option.label}</option>
                    {/each}
                  </select>
                  <input type="number" bind:value={macroLow} aria-label="Lowest" />
                  <input type="number" bind:value={macroHigh} aria-label="Highest" />
                  <button
                    type="button"
                    disabled={!macroTarget}
                    onclick={() => mapMacro(macro.name)}
                  >
                    Map
                  </button>
                </div>
              {:else}
                <div class="actions">
                  <button type="button" onclick={() => (macroFor = macro.name)}>Map…</button>
                  <button
                    type="button"
                    class="danger"
                    onclick={() =>
                      change(`Removed macro ${macro.name}`, {
                        type: "RemoveMacro",
                        column: name,
                        name: macro.name,
                      })}
                  >
                    Remove
                  </button>
                </div>
              {/if}
            </div>
          {/each}
          <form
            class="save"
            onsubmit={(e) => {
              e.preventDefault();
              addMacro();
            }}
          >
            <label>
              <span class="visually-hidden">Macro name</span>
              <input placeholder="New macro" bind:value={macroName} />
            </label>
            <button type="submit">Add macro</button>
          </form>
        </div>

        {#if result && shownAttribute}
          <!-- @req FR-488 -->
          <div class="result" aria-label="Result of the chain">
            <div class="head">
              <h3>Result of the chain</h3>
              <select bind:value={resultAttribute} aria-label="Attribute">
                {#each attributes as attribute (attribute)}
                  <option value={attribute}>{attribute}</option>
                {/each}
              </select>
            </div>
            <svg viewBox="0 0 {W} {H}" role="img" aria-label="Last 2 bars per fixture">
              {#each result.bars as bar (bar)}
                <line x1={bar * W} y1="0" x2={bar * W} y2={H} class="grid-line" />
              {/each}
              {#each result.fixtures as line, i (line.name)}
                <polyline
                  points={line.points
                    .map(
                      (v, k) =>
                        `${((k / (line.points.length - 1)) * W).toFixed(1)},${(H - (v / 100) * H).toFixed(1)}`,
                    )
                    .join(" ")}
                  style:stroke={LINE_COLOURS[i % LINE_COLOURS.length]}
                  class="line"
                />
              {/each}
            </svg>
            <ul class="now-values">
              {#each result.fixtures as line, i (line.name)}
                <li style:color={LINE_COLOURS[i % LINE_COLOURS.length]}>
                  {line.name}: {Math.round(line.now)} %
                </li>
              {/each}
            </ul>
          </div>
        {/if}
      </div>
    </div>
  {/if}
</section>

{#if picking && options}
  <!-- @req FR-474, FR-475, FR-550 -->
  <div class="backdrop" role="presentation" onclick={() => (picking = undefined)}></div>
  <div class="sheet drawer picker" role="dialog" aria-modal="true" aria-label="Acts on">
    <div class="head">
      <h3>{picking.name} acts on</h3>
      <button type="button" onclick={() => (picking = undefined)}>Close</button>
    </div>
    <input type="search" placeholder="Search" bind:value={search} aria-label="Search" />
    <ul class="tree">
      {#if options.movement}
        <li>
          <label>
            <input
              type="checkbox"
              checked={has({ type: "Group" })}
              onchange={(e) => tick({ type: "Group" }, (e.target as HTMLInputElement).checked)}
            />
            Group {name} (pan and tilt)
          </label>
        </li>
      {/if}
      {#each options.groupChannels.filter((c) => c
          .toLowerCase()
          .includes(search.toLowerCase())) as channel (channel)}
        <li>
          <label>
            <input
              type="checkbox"
              checked={has({ type: "GroupChannel", channel })}
              onchange={(e) =>
                tick({ type: "GroupChannel", channel }, (e.target as HTMLInputElement).checked)}
            />
            {name} · {channel}
          </label>
        </li>
      {/each}
      {#each options.fixtures.filter((f) => f.name
            .toLowerCase()
            .includes(search.toLowerCase()) || f.channels.some((c) => c.attribute
              .toLowerCase()
              .includes(search.toLowerCase()))) as fixture (fixture.id)}
        <li>
          {#if options.movement}
            <label>
              <input
                type="checkbox"
                checked={has({ type: "Fixture", fixture: fixture.id })}
                onchange={(e) =>
                  tick(
                    { type: "Fixture", fixture: fixture.id },
                    (e.target as HTMLInputElement).checked,
                  )}
              />
              {fixture.name}
            </label>
          {:else}
            <details open={search !== ""}>
              <summary>{fixture.name}</summary>
              <ul>
                {#each fixture.channels as channel (channel.attribute)}
                  {const target: ChainTarget = $derived({
                    type: "Channel",
                    fixture: fixture.id,
                    attribute: channel.attribute,
                  })}
                  <li class={{ covered: channel.covered }}>
                    <label>
                      <input
                        type="checkbox"
                        disabled={channel.covered}
                        checked={channel.covered || has(target)}
                        onchange={(e) => tick(target, (e.target as HTMLInputElement).checked)}
                      />
                      {channel.attribute}
                      {#if channel.covered}<small>included through the group channel</small>{/if}
                    </label>
                  </li>
                {/each}
              </ul>
            </details>
          {/if}
        </li>
      {/each}
    </ul>
    <div class="actions">
      <button type="button" onclick={() => (ticked = [])}>Nothing</button>
      <button type="button" class="primary" onclick={applyPicker}>Apply</button>
    </div>
  </div>
{/if}

<style>
  .chain-view {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    min-width: 0;
  }
  .columns {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap);
  }
  .columns button {
    flex-direction: column;
    align-items: flex-start;
    gap: 1px;
  }
  .columns button[aria-selected="true"] {
    border-color: var(--accent);
  }
  .layout {
    display: grid;
    grid-template-columns: 180px minmax(0, 1fr);
    gap: var(--pad);
  }
  .compact .layout {
    grid-template-columns: minmax(0, 1fr);
  }
  .compact .browser {
    display: none;
  }
  .browser {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .browser h3,
  .macros h3,
  .result h3,
  .device-panel h3 {
    margin: 4px 0 0;
    font-size: var(--fs-label);
    color: var(--label);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .items {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .save {
    display: flex;
    gap: 4px;
  }
  .save input {
    min-width: 0;
    flex: 1;
  }
  .main {
    display: flex;
    flex-direction: column;
    gap: var(--pad);
    min-width: 0;
  }
  .strip {
    display: flex;
    align-items: stretch;
    gap: var(--gap);
    overflow-x: auto;
    padding-bottom: 4px;
  }
  .card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    min-width: 120px;
    max-width: 180px;
    padding: 6px 8px;
    border: 1px solid var(--control-line);
    border-radius: var(--radius);
    background: var(--surface);
    text-align: left;
  }
  .card small {
    color: var(--muted);
    font-size: var(--fs-label);
  }
  .card .what {
    font-size: var(--fs-small);
    color: var(--label);
    white-space: normal;
  }
  .clip-slot {
    border-color: var(--ok-line);
  }
  .device.selected {
    border-color: var(--accent);
  }
  .device.off {
    opacity: 0.5;
  }
  .join {
    align-self: center;
    font-size: var(--fs-label);
    color: var(--muted);
    white-space: nowrap;
  }
  .join.off {
    color: var(--danger);
  }
  .device-panel,
  .macros,
  .result {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    padding: var(--pad);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--gap);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .columns-2 {
    display: grid;
    grid-template-columns: minmax(200px, 280px) minmax(0, 1fr);
    gap: var(--pad);
  }
  @media (max-width: 1023px) {
    .layout,
    .columns-2 {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .preview svg,
  .result svg {
    width: 100%;
    height: auto;
    background: var(--surface-2);
    border-radius: var(--radius);
  }
  .shape,
  .line {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2;
  }
  .formula {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .formula input.mono {
    font-family: ui-monospace, "Cascadia Mono", Menlo, monospace;
    min-height: var(--cell-h, 44px);
    width: 100%;
  }
  .formula-message {
    margin: 0;
    font-size: 0.85em;
    color: var(--text-muted, inherit);
  }
  .formula-message.error {
    color: var(--danger);
  }
  .unchanged {
    fill: none;
    stroke: var(--control-line);
    stroke-dasharray: 4 3;
  }
  .grid-line,
  .frame {
    fill: none;
    stroke: var(--line-strong);
  }
  .dot {
    fill: var(--text);
  }
  .settings {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .row,
  .param {
    display: flex;
    align-items: center;
    gap: var(--gap);
    min-height: var(--row-h);
  }
  .label {
    min-width: 7em;
    font-size: var(--fs-label);
    color: var(--label);
  }
  .param input[type="range"] {
    flex: 1;
  }
  .value {
    min-width: 5em;
    font-variant-numeric: tabular-nums;
    font-size: var(--fs-small);
  }
  .modulation {
    display: flex;
    align-items: center;
    gap: var(--gap);
    margin-left: 7em;
    font-size: var(--fs-small);
    color: var(--info);
  }
  .modulation .now {
    color: var(--accent);
  }
  .map input[type="number"] {
    width: 64px;
  }
  .macro {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-bottom: var(--gap);
    border-bottom: 1px solid var(--line);
  }
  .driver {
    color: var(--info);
  }
  .now-values {
    display: flex;
    flex-wrap: wrap;
    gap: var(--pad);
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--fs-small);
  }
  .paste-what {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  .picker {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
  }
  .tree {
    margin: 0;
    padding: 0;
    list-style: none;
    overflow-y: auto;
  }
  .tree ul {
    list-style: none;
    padding-left: var(--pad);
  }
  .tree label {
    display: flex;
    align-items: center;
    gap: var(--gap);
    min-height: var(--row-h);
  }
  .covered {
    color: var(--muted);
  }
  .undo {
    display: flex;
    align-items: center;
    gap: var(--gap);
  }
</style>
