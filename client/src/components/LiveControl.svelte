<script lang="ts">
  // One control of a page outside edit mode (FR-393, FR-399 to FR-409): it
  // operates all of its targets with its one behaviour.
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { Control } from "../protocol/Control";
  import type { State } from "../protocol/State";
  import {
    behaviourOf,
    buttonState,
    goboMessage,
    goboSlots,
    levelMessages,
    levelOf,
    mixerChannels,
    mixerMessages,
    pickerMessages,
    presetMessage,
    presetsOf,
    pressMessages,
    releaseMessages,
    rowColours,
    rowPressMessages,
    travelOf,
    xyMessages,
    type MixerChannel,
  } from "../lib/controls";
  import { cssColour } from "../lib/palettes";
  import { colourOf, labelOf, targetsOf } from "../lib/pages";
  import { linkMissing } from "../lib/controlpages";

  let {
    control,
    show,
    selection,
    send,
  }: {
    control: Control;
    show: State;
    selection: number[];
    send: (message: ClientMessage) => void;
  } = $props();

  const label = $derived(labelOf(control, show));
  const colour = $derived(colourOf(control));
  const behaviour = $derived(behaviourOf(control));
  const missing = $derived(linkMissing(control, show));
  const targets = $derived(targetsOf(control));
  // A colour row: the kind of concept 2 or a button linked to a palette (ADR-0022).
  const isRow = $derived(
    control.kind === "ColourRow" || (control.kind === "Button" && targets[0]?.type === "Palette"),
  );
  const crossfader = $derived(
    control.kind === "Crossfader" ||
      (control.kind === "Fader" && targets[0]?.type === "Crossfader"),
  );

  function sendAll(messages: ClientMessage[]) {
    for (const m of messages) send(m);
  }

  // Buttons (FR-399, FR-400).
  let held: boolean = $state(false);
  function press() {
    if (behaviour === "Flash") return;
    sendAll(pressMessages(control, show, selection));
  }
  function hold(event: PointerEvent | KeyboardEvent) {
    if (behaviour !== "Flash" || held) return;
    if (event instanceof PointerEvent) {
      (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    }
    held = true;
    sendAll(pressMessages(control, show, selection));
  }
  function letGo() {
    if (!held) return;
    held = false;
    sendAll(releaseMessages(control, show, selection));
  }
  function key(event: KeyboardEvent, down: boolean) {
    if (event.key !== " " && event.key !== "Enter") return;
    if (down && !event.repeat) hold(event);
    if (!down) letGo();
  }
  const status = $derived(buttonState(control, show, held));

  // Faders and knobs (FR-401, FR-402): the position moved here, else what devices see.
  let moved: number | undefined = $state();
  const level = $derived(levelOf(control, show, selection) ?? moved ?? 0);
  function fade(event: Event) {
    const value = Number((event.target as HTMLInputElement).value);
    moved = value;
    sendAll(levelMessages(control, show, selection, value));
  }
  const crossNumber = $derived.by(() => {
    const t = targets.find((t) => t.type === "Crossfader");
    return t?.type === "Crossfader" ? t.number : 1;
  });
  function crossfade(event: Event) {
    const position = Number((event.target as HTMLInputElement).value);
    moved = position;
    send({ type: "MoveCrossfader", crossfader: crossNumber, position });
  }
  function pickNext(event: Event) {
    const value = (event.target as HTMLSelectElement).value;
    moved = 0;
    send({ type: "SetNextScene", crossfader: crossNumber, scene: value === "" ? null : value });
  }
  const next = $derived(show.crossfaders?.find((c) => c.number === crossNumber)?.next ?? "");

  // XY pad (FR-403) and colour picker (FR-404): a point in a square or a wheel.
  let point: { x: number; y: number } | undefined = $state();
  function pointer(event: PointerEvent, wheel: boolean) {
    if (event.type === "pointerdown") {
      (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    } else if (event.buttons === 0) return;
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const x = Math.min(1, Math.max(0, (event.clientX - box.left) / box.width));
    const y = Math.min(1, Math.max(0, (event.clientY - box.top) / box.height));
    if (!wheel) {
      point = { x, y };
      sendAll(xyMessages(control, show, selection, Math.round(x * 100), Math.round((1 - y) * 100)));
      return;
    }
    const dx = x - 0.5;
    const dy = y - 0.5;
    const radius = Math.min(1, Math.hypot(dx, dy) * 2);
    const hue = ((Math.atan2(dy, dx) * 180) / Math.PI + 450) % 360;
    point = {
      x: 0.5 + (dx / Math.max(Math.hypot(dx, dy), 1e-6)) * radius * 0.5,
      y: 0.5 + (dy / Math.max(Math.hypot(dx, dy), 1e-6)) * radius * 0.5,
    };
    sendAll(pickerMessages(control, show, selection, Math.round(hue), Math.round(radius * 100)));
  }

  // Colour mixer (FR-407).
  let mix: Partial<Record<MixerChannel, number>> = $state({});
  function setMix(channel: MixerChannel, event: Event) {
    mix = { ...mix, [channel]: Number((event.target as HTMLInputElement).value) };
    sendAll(mixerMessages(control, show, selection, mix));
  }

  // Positions (FR-408): the preset pressed last on this device is marked.
  let active: number | undefined = $state();
  function recall(i: number) {
    const message = presetMessage(control, show, selection, i);
    if (message) send(message);
    active = i;
  }
</script>

<div class={["live", control.kind, { missing }]} style:--kind={colour}>
  {#if control.kind === "Label"}
    <!-- @req FR-396 -->
    <div class="label-only">{label}</div>
  {:else if isRow}
    <!-- @req FR-406, FR-059 -->
    <div class="row" role="group" aria-label={label}>
      {#each rowColours(control, show) as c (c.name)}
        <button
          type="button"
          class="swatch"
          style:--swatch={cssColour(c.colour)}
          title={c.name}
          onclick={() => sendAll(rowPressMessages(control, show, selection, c.name))}
        >
          <span class="chip" aria-hidden="true"></span>{c.name}
        </button>
      {:else}
        <small>{label}: no colours</small>
      {/each}
    </div>
  {:else if control.kind === "Button"}
    <!-- @req FR-393, FR-399, FR-400 -->
    <button
      type="button"
      class={["press", { on: status !== "Go" && status !== "Off" }]}
      onclick={press}
      onpointerdown={hold}
      onpointerup={letGo}
      onpointercancel={letGo}
      onlostpointercapture={letGo}
      onkeydown={(e) => key(e, true)}
      onkeyup={(e) => key(e, false)}
      onblur={letGo}
      aria-disabled={missing || targets.length === 0}
      aria-pressed={status !== "Go" && status !== "Off"}
    >
      <span class="name">{label}</span>
      <small>
        {missing
          ? "Scene missing"
          : targets.length === 0
            ? "Not linked"
            : behaviour === "Flash" && status !== "Flashing"
              ? "Flash"
              : status}
      </small>
    </button>
  {:else if crossfader}
    <!-- @req FR-116, FR-117 -->
    <label class="slider horizontal">
      <span class="name">{label}</span>
      <input type="range" min="0" max="100" step="1" value={moved ?? 0} oninput={crossfade} />
      <select aria-label="Next scene" value={next} onchange={pickNext}>
        <option value="">next scene …</option>
        {#each show.scenes as s (s.name)}
          <option value={s.name}>{s.name}</option>
        {/each}
      </select>
    </label>
  {:else if control.kind === "Fader" || control.kind === "Knob"}
    <!-- @req FR-401, FR-402 -->
    <label class={["slider", control.kind === "Fader" ? "vertical" : "horizontal"]}>
      <span class="name">{label}</span>
      <input
        type="range"
        min="0"
        max={travelOf(control)}
        step="1"
        value={level}
        disabled={missing || targets.length === 0}
        oninput={fade}
      />
      <output>
        {missing ? "Scene missing" : targets.length === 0 ? "Not linked" : `${Math.round(level)} %`}
      </output>
    </label>
  {:else if control.kind === "PositionPad" || control.kind === "ColourPicker"}
    <!-- @req FR-403, FR-404 -->
    <div class="surface">
      <span class="name">{label}</span>
      <div
        class={["area", { wheel: control.kind === "ColourPicker" }]}
        role="slider"
        tabindex="0"
        aria-label={control.kind === "ColourPicker"
          ? `${label}: hue and saturation`
          : `${label}: pan and tilt`}
        aria-valuenow={point ? Math.round(point.x * 100) : 50}
        onpointerdown={(e) => pointer(e, control.kind === "ColourPicker")}
        onpointermove={(e) => pointer(e, control.kind === "ColourPicker")}
      >
        {#if point}
          <span class="dot" style:left={`${point.x * 100}%`} style:top={`${point.y * 100}%`}></span>
        {/if}
      </div>
    </div>
  {:else if control.kind === "GoboWheel"}
    <!-- @req FR-405 -->
    <div class="row" role="group" aria-label={label}>
      {#each goboSlots(control, show, selection) as slot (slot)}
        <button
          type="button"
          onclick={() => {
            const m = goboMessage(control, show, selection, slot);
            if (m) send(m);
          }}
        >
          {slot}
        </button>
      {:else}
        <small>{label}: no gobo wheel on its fixtures</small>
      {/each}
    </div>
  {:else if control.kind === "ColourMixer"}
    <!-- @req FR-407 -->
    <div class="mixer" role="group" aria-label={label}>
      {#each mixerChannels(control.mixer ?? "Rgb") as channel (channel)}
        <label>
          <span>{channel}</span>
          <input
            type="range"
            min="0"
            max="255"
            step="1"
            value={mix[channel] ?? 0}
            oninput={(e) => setMix(channel, e)}
          />
        </label>
      {/each}
    </div>
  {:else if control.kind === "Positions"}
    <!-- @req FR-408 -->
    <div class="row" role="group" aria-label={label}>
      {#each presetsOf(control) as preset, i (preset.name)}
        <button
          type="button"
          class={{ on: active === i }}
          aria-pressed={active === i}
          onclick={() => recall(i)}
        >
          {preset.name}
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .live {
    height: 100%;
    min-width: 0;
    display: flex;
    border-top: 3px solid var(--kind);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .live > * {
    flex: 1;
    min-width: 0;
  }
  .missing {
    border-top-style: dashed;
    border-top-color: var(--danger-line);
  }
  .name {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 100%;
  }
  small,
  output {
    font-size: var(--fs-label);
    font-weight: 400;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .label-only {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 4px;
    font-weight: 600;
    color: var(--label);
  }
  .press {
    height: 100%;
    flex-direction: column;
    gap: 2px;
    padding: 4px;
    background: var(--surface);
    border: 1px solid var(--control-line);
    border-top: 0;
    white-space: normal;
  }
  .press.on {
    background: var(--kind);
    border-color: var(--kind);
    color: var(--accent-ink);
  }
  .press.on small {
    color: var(--accent-ink);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    padding: 2px;
    align-content: flex-start;
    overflow: auto;
  }
  .row button {
    flex: 1 1 4rem;
    min-height: var(--live-h);
    font-size: var(--fs-small);
  }
  .row button.on {
    background: var(--kind);
    color: var(--accent-ink);
  }
  .swatch {
    gap: 4px;
    padding: 0 6px;
  }
  .chip {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    border: 1px solid var(--line);
    background: var(--swatch);
    flex: none;
  }
  .slider,
  .surface,
  .mixer {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 4px;
    font-size: var(--fs-small);
    text-transform: none;
    letter-spacing: normal;
    color: var(--text);
  }
  .slider.vertical input {
    flex: 1;
    writing-mode: vertical-lr;
    direction: rtl;
    height: auto;
    min-height: 0;
    width: var(--live-h);
  }
  .slider.horizontal input,
  .mixer input {
    width: 100%;
  }
  .mixer label {
    display: grid;
    grid-template-columns: 3rem 1fr;
    align-items: center;
    width: 100%;
    gap: 4px;
  }
  .area {
    position: relative;
    flex: 1;
    width: 100%;
    min-height: var(--live-h);
    border: 1px solid var(--control-line);
    border-radius: var(--radius);
    background:
      linear-gradient(var(--line) 1px, transparent 1px) 0 0 / 25% 25%,
      linear-gradient(90deg, var(--line) 1px, transparent 1px) 0 0 / 25% 25%,
      var(--surface-2);
    touch-action: none;
  }
  .area.wheel {
    aspect-ratio: 1;
    width: auto;
    max-width: 100%;
    border-radius: 50%;
    background:
      radial-gradient(circle, #fff 0%, transparent 70%),
      conic-gradient(red, yellow, lime, cyan, blue, magenta, red);
  }
  .dot {
    position: absolute;
    width: 14px;
    height: 14px;
    margin: -7px 0 0 -7px;
    border-radius: 50%;
    border: 2px solid var(--text);
    background: var(--kind);
    pointer-events: none;
  }
</style>
