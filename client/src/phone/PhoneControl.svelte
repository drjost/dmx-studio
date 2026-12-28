<script lang="ts">
  import { onDestroy } from "svelte";
  // One control card of a page on the phone (board Phone, FR-504): a card with
  // a state line for buttons, a vertical fader with its value, a palette of
  // swatches and a position pad. Other kinds sit in a card as on the wide layout.
  import DisplayControl from "../components/DisplayControl.svelte";
  import LiveControl from "../components/LiveControl.svelte";
  import MuteButton from "../components/MuteButton.svelte";
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { Control } from "../protocol/Control";
  import type { State } from "../protocol/State";
  import {
    levelMessages,
    positionMessage,
    derivedLevel,
    rememberedLevel,
    isHeld,
    operateButton,
    releaseLater,
    rowColours,
    rowPressMessages,
    travelOf,
    xyMessages,
  } from "../lib/controls";
  import { channelMark } from "../lib/channelvalue";
  import { linkMissing } from "../lib/controlpages";
  import { useStripe } from "../lib/stripe.svelte";
  import { isLinked } from "../lib/livecard";
  import { isDisplay } from "../lib/displays";
  import { colourOf, labelOf, targetsOf } from "../lib/pages";
  import { buttonOn, buttonSub, padText } from "../lib/phone";
  import { cssColour } from "../lib/palettes";
  import { controlMute, isSource } from "../lib/mute";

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
  // Only the fader card: the other kinds get theirs in LiveControl.
  // @req FR-902
  const stripe = useStripe(
    () => control,
    () => show,
    () => selection,
    () => send,
  );
  const targets = $derived(targetsOf(control));
  const missing = $derived(linkMissing(control, show));
  const isPalette = $derived(
    control.kind === "ColourRow" || (control.kind === "Button" && targets[0]?.type === "Palette"),
  );
  const isCrossfader = $derived(
    control.kind === "Crossfader" ||
      (control.kind === "Fader" && targets[0]?.type === "Crossfader"),
  );
  const kind = $derived(
    isPalette
      ? "palette"
      : isCrossfader
        ? "other"
        : control.kind === "Button"
          ? "button"
          : control.kind === "Fader"
            ? "fader"
            : control.kind === "PositionPad"
              ? "pad"
              : "other",
  );

  // The fader and the pad are drawn here; the other kinds get their "M" in
  // LiveControl.
  // @req FR-1282, FR-1284
  const mutable = $derived((kind === "fader" || kind === "pad") && isSource(show, control));

  function sendAll(messages: ClientMessage[]) {
    for (const m of messages) send(m);
  }

  // Buttons: a tap goes, a Flash button holds while it is pressed (FR-399, FR-400).
  let held = $state(false);
  // @req FR-1068, FR-1072
  let touched = $state(false);
  const on = $derived(buttonOn(control, show, held || touched));
  // @req FR-1051: a button that acts when it is let go is held.
  const holds = $derived(isHeld(control));
  function press() {
    if (!holds) operateButton(control, show, selection, true, send);
  }
  function hold(event: PointerEvent) {
    if (!holds || held) return;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    held = true;
    operateButton(control, show, selection, true, send);
  }
  function letGo() {
    touched = false;
    if (!held) return;
    held = false;
    operateButton(control, show, selection, false, send);
  }
  onDestroy(() => {
    if (!held) return;
    releaseLater(control, show, selection, send);
  });

  // Faders (FR-401).
  let moved: number | undefined = $state();
  // What the fixtures show, else the position moved here until the server reports it, else the
  // position the server kept for every device (FR-401, FR-009).
  const kept = $derived(rememberedLevel(control, show));
  const level = $derived(derivedLevel(control, show, selection) ?? moved ?? kept ?? 0);
  $effect(() => {
    if (moved !== undefined && kept !== undefined && Math.abs(kept - moved) < 0.5)
      moved = undefined;
  });
  // @req FR-722: the output of the channel while another source wins.
  const mark = $derived(channelMark(control, show));
  // Where the value of the knob (22 px along the travel) would stand at the mark.
  const at = $derived(`calc(11px + (100% - 22px) * ${(mark ?? 0) / 100})`);
  const markLine = $derived(
    mark === undefined
      ? undefined
      : `linear-gradient(to top, transparent calc(${at} - 1px), var(--text) 0 calc(${at} + 2px), transparent 0)`,
  );
  function fade(event: Event) {
    const value = Number((event.target as HTMLInputElement).value);
    moved = value;
    send(positionMessage(control, value));
    sendAll(levelMessages(control, show, selection, value));
  }

  // The pad (FR-403): pan to the right, tilt up.
  let point: { x: number; y: number } | undefined = $state();
  function pad(event: PointerEvent) {
    if (event.type === "pointerdown") {
      (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    } else if (event.buttons === 0) return;
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const x = Math.min(1, Math.max(0, (event.clientX - box.left) / box.width));
    const y = Math.min(1, Math.max(0, (event.clientY - box.top) / box.height));
    point = { x, y };
    sendAll(xyMessages(control, show, selection, Math.round(x * 100), Math.round((1 - y) * 100)));
  }

  // The palette (FR-954): the swatch pressed last on this device carries a ring.
  let chosen: string | undefined = $state();
  function swatch(name: string) {
    chosen = name;
    sendAll(rowPressMessages(control, show, selection, name));
  }
</script>

<div
  class={["card", kind, { on: kind === "button" && on, mutable, muted: mutable && control.muted }]}
  style:--kind={colour}
>
  {#if mutable}
    <!-- @req FR-1282, FR-1284 -->
    <span class="corner">
      <MuteButton
        name={control.name}
        muted={control.muted ?? false}
        onclick={() => send(controlMute(control.name, !control.muted))}
      />
    </span>
  {/if}
  {#if isDisplay(control)}
    <!-- @req FR-914 -->
    <DisplayControl {control} {show} {send} phone />
  {:else if kind === "fader"}
    <!-- @req FR-401, FR-504 -->
    <span class="cap">{label}</span>
    <input
      class="vf fader-vertical"
      type="range"
      min="0"
      max={travelOf(control)}
      step="1"
      value={level}
      disabled={missing || !isLinked(control, show)}
      aria-label={label}
      style:accent-color={colour}
      style:background-image={markLine}
      style:--fader-fill={colour}
      style:--knob-stripe={stripe.colour}
      oninput={fade}
    />
    <span class="mono value" style:color={colour}>
      {missing ? "missing" : !isLinked(control, show) ? "not linked" : `${Math.round(level)}%`}
      {#if mark !== undefined}<small>out&nbsp;{Math.round(mark)}%</small>{/if}
    </span>
  {:else if kind === "button"}
    <!-- @req FR-393, FR-399, FR-400, FR-504 -->
    <button
      type="button"
      class="press"
      aria-pressed={on}
      aria-disabled={missing || !isLinked(control, show)}
      onclick={press}
      onpointerdown={(e) => {
        touched = true;
        hold(e);
      }}
      onpointerup={letGo}
      onpointerleave={() => (touched = false)}
      onpointercancel={letGo}
      onlostpointercapture={letGo}
    >
      <span class="dot" style:background={on ? colour : "var(--line-strong)"}></span>
      <span class="name">{label}</span>
      <span class="state">
        {missing ? "scene missing" : buttonSub(control, show, held || touched)}
      </span>
    </button>
  {:else if kind === "palette"}
    <!-- @req FR-954, FR-504 -->
    <div class="inner" role="group" aria-label={label}>
      <span class="cap left">{label}</span>
      <div class="swatches">
        {#each rowColours(control, show) as c (c.name)}
          <button
            type="button"
            class="swatch"
            aria-label={c.name}
            aria-pressed={chosen === c.name}
            style:background={cssColour(c.colour)}
            onclick={() => swatch(c.name)}
          ></button>
        {:else}
          <small>no colours</small>
        {/each}
      </div>
    </div>
  {:else if kind === "pad"}
    <!-- @req FR-403, FR-504 -->
    {const text = $derived(padText((point?.x ?? 0.5) * 100, (1 - (point?.y ?? 0.5)) * 100))}
    <div class="inner">
      <span class="cap left">{label} · {text}</span>
      <div
        class="area"
        role="slider"
        tabindex="0"
        aria-label={label}
        aria-valuenow={Math.round((point?.x ?? 0.5) * 100)}
        aria-valuetext={text}
        onpointerdown={pad}
        onpointermove={pad}
      >
        <span
          class="knob"
          style:left={`${(point?.x ?? 0.5) * 100}%`}
          style:top={`${(point?.y ?? 0.5) * 100}%`}
        ></span>
      </div>
    </div>
  {:else}
    <LiveControl {control} {show} {selection} {send} />
  {/if}
</div>

<style>
  .card {
    position: relative;
    height: 100%;
    min-width: 0;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 12px;
  }
  .corner {
    position: absolute;
    top: 4px;
    right: 4px;
    z-index: 2;
    display: flex;
  }
  .card.mutable .cap {
    padding-right: 24px;
  }
  /* @req FR-1284 */
  .card.muted > :not(.corner) {
    opacity: 0.45;
  }
  .card.on {
    border-color: var(--kind);
    background: color-mix(in srgb, var(--kind) 14%, var(--surface));
  }
  .card.fader {
    align-items: center;
    gap: 4px;
    padding: 8px 4px;
  }
  .cap {
    font-size: 11px;
    font-weight: 700;
    color: var(--muted);
    text-align: center;
    line-height: 1.2;
  }
  .cap.left {
    text-align: left;
  }
  .vf {
    flex: 1;
    min-height: 0;
    width: 44px;
    margin: 0;
    padding: 0;
    writing-mode: vertical-lr;
    direction: rtl;
    cursor: ns-resize;
  }
  .value {
    font-size: 13px;
    font-weight: 700;
  }
  .press {
    flex: 1;
    min-height: 0;
    flex-direction: column;
    align-items: flex-start;
    justify-content: space-between;
    padding: 10px;
    background: transparent;
    border: 0;
    border-radius: 0;
    text-align: left;
    white-space: normal;
    touch-action: manipulation;
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 5px;
  }
  .name {
    font-size: 15px;
    font-weight: 700;
    line-height: 1.2;
  }
  .state {
    font-size: 11px;
    font-weight: 400;
    color: var(--muted);
  }
  .inner {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px;
  }
  .swatches {
    flex: 1;
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 6px;
  }
  .swatch {
    min-height: 44px;
    padding: 0;
    border: 2px solid transparent;
    border-radius: 8px;
  }
  .swatch[aria-pressed="true"] {
    border-color: #fff;
  }
  .area {
    position: relative;
    flex: 1;
    min-height: 44px;
    border-radius: 8px;
    border: 1px solid var(--line);
    background:
      linear-gradient(var(--line-soft) 1px, transparent 1px) 0 0 / 25% 25%,
      linear-gradient(90deg, var(--line-soft) 1px, transparent 1px) 0 0 / 25% 25%,
      var(--bg);
    touch-action: none;
  }
  .knob {
    position: absolute;
    width: 22px;
    height: 22px;
    margin: -11px 0 0 -11px;
    border-radius: 11px;
    background: var(--kind);
    border: 2px solid var(--bg);
    pointer-events: none;
  }
  .card.other {
    border: 0;
    background: transparent;
  }
</style>
