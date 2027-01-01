<script lang="ts">
  import { fullOnDouble } from "../lib/doubletap";
  import { onDestroy } from "svelte";
  // One control of a page outside edit mode (FR-393, FR-399 to FR-409): it
  // operates all of its targets with its one behaviour.
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { Control } from "../protocol/Control";
  import type { State } from "../protocol/State";
  import {
    behaviourOf,
    controlMax,
    buttonState,
    goboMessage,
    goboSlots,
    levelMessages,
    positionMessage,
    levelOf,
    rememberedLevel,
    mixerMessages,
    OUTPUT_OF,
    pickerMessages,
    pickerPartMessages,
    presetMessage,
    presetsOf,
    isHeld,
    operateButton,
    releaseLater,
    SAVE_HOLD_MS,
    savesScene,
    rowColours,
    rowPressMessages,
    travelOf,
    normalOf,
    xyMessages,
    type MixerChannel,
  } from "../lib/controls";
  import { cssColour } from "../lib/palettes";
  import {
    buttonWord,
    canMute,
    description,
    dial,
    hasMute,
    isLinked,
    MIXER_LOOK,
    mixerValue,
    partPercent,
    percentValue,
    pickerValue,
    shownParts,
    wheelColour,
    xyValue,
    type Value,
  } from "../lib/livecard";
  import { levelDmx } from "../lib/channelsview";
  import { onlyMaster } from "../lib/mute";
  import { buttonLook, SYMBOLS } from "../lib/buttonlook";
  import { gridColours, screenColour } from "../lib/colourgrid";
  import LiveCard from "./LiveCard.svelte";
  import { colourOf, labelOf, targetsOf } from "../lib/pages";
  import { channelMark } from "../lib/channelvalue";
  import { hueSaturation, remoteColour } from "../lib/groupcolour";
  import { linkMissing } from "../lib/controlpages";
  import {
    controlTag,
    isScenePart,
    recallSceneMessage,
    sceneMark,
    sceneSummary,
  } from "../lib/scenes";
  import { hasOutputRows } from "../lib/rows";
  import type { RowOutput } from "../protocol/RowOutput";
  import { scenesView } from "../lib/scenesview.svelte";
  import { useStripe } from "../lib/stripe.svelte";
  import { createHold } from "../lib/hold.svelte";
  import { isDisplay } from "../lib/displays";
  import DisplayControl from "./DisplayControl.svelte";
  import ColourGrid from "./ColourGrid.svelte";

  let {
    control,
    show,
    selection,
    send,
    phone = false,
    editing = false,
  }: {
    control: Control;
    show: State;
    selection: number[];
    send: (message: ClientMessage) => void;
    /** The card on the phone, which holds the same parts (FR-1459). */
    phone?: boolean;
    /** A preview in edit mode, which has no "M" (FR-1432). */
    editing?: boolean;
  } = $props();

  const label = $derived(labelOf(control, show));
  const colour = $derived(colourOf(control));
  // @req FR-1462, FR-1468: the colour of the stripe in the cap of a fader.
  const stripe = useStripe(
    () => control,
    () => show,
    () => selection,
    () => send,
  );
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

  // Buttons (FR-399, FR-400, FR-1051): one that acts when it is let go is held.
  let held: boolean = $state(false);
  const saves = $derived(savesScene(control));
  const holds = $derived(!saves && isHeld(control));
  // @req FR-1065: a button that saves the scene acts after a hold of 1 s.
  let saving: ReturnType<typeof setTimeout> | undefined;
  let saved: boolean = $state(false);
  function startSave() {
    // @req FR-1466
    if (!saves || saving || control.muted) return;
    saving = setTimeout(() => {
      operateButton(control, show, selection, true, send);
      operateButton(control, show, selection, false, send);
      saved = show.buttons_save === true;
      setTimeout(() => (saved = false), 1000);
    }, SAVE_HOLD_MS);
  }
  function endSave() {
    clearTimeout(saving);
    saving = undefined;
  }
  onDestroy(endSave);
  function press() {
    if (holds || saves) return;
    operateButton(control, show, selection, true, send);
  }
  function hold(event: PointerEvent | KeyboardEvent) {
    startSave();
    if (!holds || held) return;
    if (event instanceof PointerEvent) {
      (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    }
    held = true;
    operateButton(control, show, selection, true, send);
  }
  function letGo() {
    endSave();
    touched = false;
    if (!held) return;
    held = false;
    operateButton(control, show, selection, false, send);
  }
  // A held button that leaves the screen, as by "Go to page", still releases.
  onDestroy(() => {
    if (!held) return;
    releaseLater(control, show, selection, send);
  });
  function key(event: KeyboardEvent, down: boolean) {
    if (event.key !== " " && event.key !== "Enter") return;
    if (down && !event.repeat) hold(event);
    if (!down) letGo();
  }
  // @req FR-1068: a button that only acts on a press is lit while it is held too.
  let touched: boolean = $state(false);
  const status = $derived(buttonState(control, show, held || touched));
  // @req FR-989, FR-846: a control may feed an effect input without a target.
  const idle = $derived(!isLinked(control, show));
  const lit = $derived(status !== "Go" && status !== "Off");
  const word = $derived(buttonWord(control, show, held || touched));
  /** The value place of a button: a state, or why it does nothing (FR-1433). */
  const stateText = $derived(
    saves && !show.buttons_save
      ? "Scene saving is off (Settings › Scenes)"
      : saved
        ? "Saved"
        : saves
          ? "Hold 1 s to save"
          : missing
            ? "Scene missing"
            : idle
              ? "No target or action"
              : word,
  );
  /** A colour of the row chosen on this device (marked with a white ring). */
  let chosenColour: string | undefined = $state();
  const crossCurrent = $derived(show.current_scene ?? "");
  // @req FR-1138: the scenes of a scene list, the chosen ones in their order.
  const listed = $derived(
    control.scenes?.length
      ? control.scenes.flatMap((name) => show.scenes.filter((s) => s.name === name))
      : show.scenes,
  );
  // @req FR-1135: what the Scenes panel shows about this control.
  const tag = $derived(
    scenesView.selected && isScenePart(control)
      ? controlTag(show, scenesView.selected, control.name)
      : null,
  );

  // Faders and knobs (FR-401, FR-402): the position moved here, else what devices see.
  let moved: number | undefined = $state();
  // The server's kept position, also used by the crossfader (FR-401, FR-009).
  const kept = $derived(rememberedLevel(control, show));
  // @req FR-1506: the position set here is held until the server confirms it.
  const positions = createHold();
  // @req FR-1590, FR-1602: a control with rows keeps its own position through mute and mixing.
  const reported = () => levelOf(control, show, selection);
  const level = $derived(positions.show("level", reported() ?? moved ?? 0));
  const knob = $derived(dial(level, travelOf(control)));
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
    setLevel(value);
  }
  function setLevel(value: number) {
    moved = value;
    positions.move("level", value, reported);
    send(positionMessage(control, value));
    sendAll(levelMessages(control, show, selection, value));
  }
  // @req FR-1287, FR-1288, FR-1289: the card captures a vertical drag.
  const KNOB_PIXELS = 200;
  const locked = $derived(missing || idle);
  let turning: { pointer: number; y: number; value: number; sent: number } | undefined;
  function grabKnob(event: PointerEvent) {
    if (event.button !== 0 || locked || turning) return;
    event.preventDefault();
    const card = event.currentTarget as HTMLElement;
    card.focus();
    card.setPointerCapture?.(event.pointerId);
    turning = { pointer: event.pointerId, y: event.clientY, value: level, sent: level };
  }
  function turnKnob(event: PointerEvent) {
    if (!turning || event.pointerId !== turning.pointer) return;
    const travel = travelOf(control);
    const step = ((turning.y - event.clientY) * travel) / KNOB_PIXELS;
    turning.y = event.clientY;
    turning.value = Math.max(
      0,
      Math.min(travel, turning.value + step * (event.shiftKey ? 0.1 : 1)),
    );
    const next = Math.round(turning.value);
    if (next === Math.round(turning.sent)) return;
    turning.sent = next;
    setLevel(next);
  }
  function freeKnob(event: PointerEvent) {
    if (event.pointerId === turning?.pointer) turning = undefined;
  }
  // @req FR-1290
  function keyKnob(event: KeyboardEvent) {
    const percent = {
      ArrowUp: 1,
      ArrowRight: 1,
      ArrowDown: -1,
      ArrowLeft: -1,
      PageUp: 10,
      PageDown: -10,
      Home: -100,
      End: 100,
    }[event.key];
    if (percent === undefined || locked) return;
    event.preventDefault();
    const travel = travelOf(control);
    setLevel(Math.max(0, Math.min(travel, Math.round(level + (percent * travel) / 100))));
  }
  const crossNumber = $derived.by(() => {
    const t = targets.find((t) => t.type === "Crossfader");
    return t?.type === "Crossfader" ? t.number : 1;
  });
  function crossfade(event: Event) {
    const position = Number((event.target as HTMLInputElement).value);
    moved = position;
    positions.move("cross", position, () => rememberedLevel(control, show));
    send(positionMessage(control, position));
    send({ type: "MoveCrossfader", crossfader: crossNumber, position });
  }
  function pickNext(event: Event) {
    const value = (event.target as HTMLSelectElement).value;
    moved = 0;
    positions.move("cross", 0, () => rememberedLevel(control, show));
    send(positionMessage(control, 0));
    send({ type: "SetNextScene", crossfader: crossNumber, scene: value === "" ? null : value });
  }
  const next = $derived(show.crossfaders?.find((c) => c.number === crossNumber)?.next ?? "");

  // @req FR-1521: what the server holds of an output, which every device shows.
  const reportedOutput = (output: RowOutput) =>
    show.control_outputs
      ?.find((c) => c.control === control.name)
      ?.outputs.find((o) => o.output === output)?.level;
  /** The same for a colour part, on the 0 to 255 of its slider. */
  const reportedPart = (part: MixerChannel) => {
    const level = reportedOutput(OUTPUT_OF[part]);
    return level === undefined ? undefined : Math.round(level * 2.55);
  };
  /** The sliders of the parts: the server's value, held while moved here. */
  // @req FR-1506, FR-1521
  function sliders(local: Partial<Record<MixerChannel, number>>) {
    const shown = { ...local };
    if (!hasOutputRows(control)) return shown;
    for (const part of Object.keys(OUTPUT_OF) as MixerChannel[]) {
      const value = positions.show(`out:${part}`, reportedPart(part));
      if (value !== undefined) shown[part] = value;
    }
    return shown;
  }

  // XY pad (FR-403) and colour picker (FR-404): a point in a square or a wheel.
  let point: { x: number; y: number } | undefined = $state();
  /** The colour last picked on this device (the small swatch beside the wheel). */
  let picked: string | undefined = $state();
  /** Whether the operator is dragging on the wheel right now. */
  let dragging = $state(false);
  // @req FR-726, FR-722: a picker on the colour of a group shows that colour.
  const remote = $derived(remoteColour(control, show));
  /** Whether the server's colour is the one picked on the wheel here. */
  function confirmed(): number {
    if (!remote || !point) return 0;
    const { hue, saturation } = hueSaturation(remote);
    const angle = ((hue - 90) * Math.PI) / 180;
    const x = 0.5 + (Math.cos(angle) * saturation) / 200;
    const y = 0.5 + (Math.sin(angle) * saturation) / 200;
    return Math.hypot(x - point.x, y - point.y) < 0.02 ? 1 : 0;
  }
  // @req FR-1506
  const wheelHeld = $derived(dragging || positions.show("wheel", 0) === 1);
  const wheelPoint = $derived.by(() => {
    if (!remote || wheelHeld) return point;
    const { hue, saturation } = hueSaturation(remote);
    const angle = ((hue - 90) * Math.PI) / 180;
    return {
      x: 0.5 + (Math.cos(angle) * saturation) / 200,
      y: 0.5 + (Math.sin(angle) * saturation) / 200,
    };
  });
  const wheelSwatch = $derived(remote && !wheelHeld ? cssColour(remote) : picked);
  function pointer(event: PointerEvent, wheel: boolean) {
    if (event.type === "pointerdown") {
      (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    } else if (event.buttons === 0) return;
    dragging = wheel;
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const x = Math.min(1, Math.max(0, (event.clientX - box.left) / box.width));
    const y = Math.min(1, Math.max(0, (event.clientY - box.top) / box.height));
    if (!wheel) {
      point = { x, y };
      const [pan, tilt] = [Math.round(x * 100), Math.round((1 - y) * 100)];
      if (hasOutputRows(control)) {
        positions.move("out:X", pan, () => reportedOutput("X"));
        positions.move("out:Y", tilt, () => reportedOutput("Y"));
      }
      sendAll(xyMessages(control, show, selection, pan, tilt));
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
    picked = wheelColour(hue, radius);
    positions.move("wheel", 1, confirmed);
    sendAll(pickerMessages(control, show, selection, Math.round(hue), Math.round(radius * 100)));
  }

  // @req FR-1521: the point of the pad as the server holds it.
  const padPoint = $derived.by(() => {
    if (!hasOutputRows(control)) return point;
    const x = positions.show("out:X", reportedOutput("X"));
    const y = positions.show("out:Y", reportedOutput("Y"));
    return x === undefined || y === undefined ? point : { x: x / 100, y: 1 - y / 100 };
  });

  // Colour mixer (FR-407).
  let mix: Partial<Record<MixerChannel, number>> = $state({});
  const mixShown = $derived(sliders(mix));
  function setMix(channel: MixerChannel, event: Event) {
    const value = Number((event.target as HTMLInputElement).value);
    // The other parts go on from what is shown, not from what was moved here.
    mix = { ...mixShown, [channel]: value };
    positions.move(`out:${channel}`, value, () => reportedPart(channel));
    sendAll(mixerMessages(control, show, selection, mix));
  }

  // @req FR-1244: white, amber and UV beside the colour wheel.
  let extra: Partial<Record<MixerChannel, number>> = $state({});
  const extraShown = $derived(sliders(extra));
  function setPart(channel: MixerChannel, event: Event) {
    const value = Number((event.target as HTMLInputElement).value);
    extra = { ...extra, [channel]: value };
    positions.move(`out:${channel}`, value, () => reportedPart(channel));
    sendAll(pickerPartMessages(control, show, selection, channel, value));
  }

  // Positions (FR-408): the preset pressed last on this device is marked.
  let active: number | undefined = $state();
  /** The gobo slot chosen last on this device. */
  let slotChosen: string | undefined = $state();
  function recall(i: number) {
    const message = presetMessage(control, show, selection, i);
    if (message) send(message);
    active = i;
  }

  // ---- The one card (FR-1430) ----
  const buttonCard = $derived(control.kind === "Button" && !isRow);
  // @req FR-1458
  const onerow = $derived(phone && buttonCard && control.h === 1);
  // @req FR-1453, FR-1454
  const look = $derived(buttonCard ? buttonLook(control, lit) : undefined);
  // @req FR-1448
  const parts = $derived(shownParts(control, show, selection));
  const sidebars = $derived(parts.filter((p) => p === "White" || p === "Amber" || p === "UV"));
  const huePoint = $derived.by(() => {
    if (!wheelPoint) return undefined;
    const [dx, dy] = [wheelPoint.x - 0.5, wheelPoint.y - 0.5];
    return {
      hue: ((Math.atan2(dy, dx) * 180) / Math.PI + 450) % 360,
      saturation: Math.min(1, Math.hypot(dx, dy) * 2) * 100,
    };
  });
  const nothing = $derived<Value | undefined>(
    missing ? { full: "Scene missing" } : idle ? { full: "No target" } : undefined,
  );
  // @req FR-1449
  const colourChosen = $derived.by((): Value | undefined => {
    if (chosenColour === undefined) return undefined;
    const swatch =
      control.kind === "ColourGrid"
        ? gridColours(control).find((c) => c.name === chosenColour)
        : rowColours(control, show).find((c) => c.name === chosenColour);
    if (!swatch) return undefined;
    return {
      full: chosenColour,
      swatch: "colour" in swatch ? cssColour(swatch.colour) : screenColour(swatch),
    };
  });
  // @req FR-1560: a source shows its own position, not the mixed output.
  const levelMax = $derived.by(() => {
    if (control.kind !== "Fader" && control.kind !== "Knob") return undefined;
    if (onlyMaster(show, control) || behaviourOf(control) === "Speed") return undefined;
    return controlMax(control, show, selection);
  });
  /** The value of the card by kind (FR-1441 to FR-1451). */
  // @req FR-1441, FR-1442, FR-1443, FR-1444, FR-1445, FR-1450, FR-1451
  const value = $derived.by((): Value | undefined => {
    if (isRow || control.kind === "ColourGrid") return colourChosen;
    if (crossfader) return percentValue(moved ?? kept ?? 0);
    switch (control.kind) {
      case "Fader":
      case "Knob":
        if (nothing) return nothing;
        return levelMax === undefined
          ? percentValue(level)
          : { ...percentValue(level), dmx: levelDmx(level, levelMax) };
      case "Button":
        return stateText ? { full: stateText } : undefined;
      case "PositionPad":
        return xyValue(control, (padPoint?.x ?? 0.5) * 100, (1 - (padPoint?.y ?? 0.5)) * 100);
      case "ColourPicker":
        return pickerValue(huePoint, extraShown, parts, wheelSwatch);
      case "ColourMixer":
        return mixerValue(mixShown, parts);
      case "Positions":
        return active === undefined ? undefined : named(presetsOf(control)[active]?.name);
      case "GoboWheel":
        return named(slotChosen);
      case "SceneList":
        return named(listed.find((s) => s.name === show.current_scene)?.name);
      default:
        return undefined;
    }
  });
  function named(name: string | undefined): Value | undefined {
    return name === undefined ? undefined : { full: name };
  }
  // @req FR-1469: the output of a Channel value fader takes the place of the description.
  const text = $derived(
    mark === undefined || Math.round(mark) === Math.round(level)
      ? description(control, show)
      : { text: `out ${Math.round(mark)}%`, own: true },
  );
  // @req FR-1432, FR-1466, FR-1591, FR-1282
  const mute = $derived(
    !editing && hasMute(control)
      ? {
          muted: control.muted ?? false,
          can: canMute(control, show),
          master: onlyMaster(show, control),
          toggle: () => send({ type: "SetControlMute", control: control.name, on: !control.muted }),
        }
      : undefined,
  );
  const pressHandlers = $derived({
    type: "button" as const,
    onclick: press,
    onpointerdown: (e: PointerEvent) => {
      touched = true;
      hold(e);
    },
    onpointerup: letGo,
    onpointerleave: () => (touched = false),
    onpointercancel: letGo,
    onlostpointercapture: letGo,
    onkeydown: (e: KeyboardEvent) => key(e, true),
    onkeyup: (e: KeyboardEvent) => key(e, false),
    onblur: letGo,
    "aria-disabled": missing || idle,
    "aria-pressed": lit,
  });
</script>

{#snippet symbolDrawing()}
  <!-- @req FR-1457 -->
  {#if look?.symbol === "Number"}
    <span class="badge">{control.badge ?? 1}</span>
  {:else if look?.symbol}
    {const drawing = $derived(SYMBOLS[look.symbol])}
    <svg
      class="drawing"
      viewBox="0 0 24 24"
      fill={drawing.filled ? "currentColor" : "none"}
      stroke="currentColor"
      stroke-width="2"
      stroke-linecap="round"
      stroke-linejoin="round"
      data-symbol={look.symbol}
      aria-hidden="true"
    >
      <path d={drawing.d}></path>
    </svg>
  {/if}
{/snippet}

{#if isDisplay(control)}
  <!-- @req FR-907, FR-909, FR-1435 -->
  <LiveCard kind={control.kind} title={label} {colour} description={text} tag={tag?.text}>
    <DisplayControl {control} {show} {send} {phone} framed={false} />
  </LiveCard>
{:else if control.kind === "Label"}
  <!-- @req FR-396, FR-1436 -->
  <LiveCard kind="Label" title={label} {colour} />
{:else}
  <LiveCard
    kind={control.kind}
    title={label}
    {colour}
    classes={{
      missing,
      lit,
      framed: tag?.framed,
      on: buttonCard && lit,
      pushed: buttonCard && word === "Held",
      blink: buttonCard && status === "Modified",
      phone,
    }}
    description={onerow ? undefined : text}
    {value}
    {mute}
    press={buttonCard ? pressHandlers : undefined}
    slider={control.kind === "Knob"
      ? {
          max: travelOf(control),
          now: Math.round(level),
          text: missing ? "Scene missing" : (value?.full ?? ""),
          disabled: locked,
          onpointerdown: grabKnob,
          onpointermove: turnKnob,
          onpointerup: freeKnob,
          onpointercancel: freeKnob,
          onlostpointercapture: freeKnob,
          onkeydown: keyKnob,
        }
      : undefined}
    {look}
    {onerow}
    symbol={look?.symbol ? symbolDrawing : undefined}
    tag={tag?.text}
  >
    {#if control.kind === "SceneList"}
      <!-- @req FR-1138, FR-1137, FR-1467 -->
      <div class="scenelist">
        {#each listed as s (s.name)}
          {const state = $derived(sceneMark(show, s.name))}
          {const face = $derived(
            buttonLook({ ...control, fill: undefined, symbol: undefined }, state !== "off"),
          )}
          <button
            type="button"
            class={{ on: state !== "off", blink: state === "modified" }}
            style:background-color={face.fill}
            style:background-image={face.hatch}
            style:color={face.ink}
            aria-pressed={state !== "off"}
            title={sceneSummary(s)}
            onclick={() => !control.muted && send(recallSceneMessage(s.name))}
          >
            {s.name}
          </button>
        {/each}
      </div>
    {:else if control.kind === "ColourGrid"}
      <!-- @req FR-1161, FR-1163 -->
      <ColourGrid {control} {show} {selection} {send} bind:sent={chosenColour} />
    {:else if isRow}
      <!-- @req FR-954, FR-951 -->
      <div class="swatches" style:--count={Math.max(1, rowColours(control, show).length)}>
        {#each rowColours(control, show) as c (c.name)}
          <button
            type="button"
            class={["swatch", { chosen: chosenColour === c.name }]}
            style:--swatch={cssColour(c.colour)}
            title={c.name}
            aria-label={c.name}
            aria-pressed={chosenColour === c.name}
            onclick={() => {
              // @req FR-1466
              if (control.muted) return;
              chosenColour = c.name;
              sendAll(rowPressMessages(control, show, selection, c.name));
            }}
          ></button>
        {:else}
          <small>{label}: no colours</small>
        {/each}
      </div>
    {:else if crossfader}
      <!-- @req FR-116, FR-117 -->
      <div class="cross">
        <div class="ab">
          <span class="a">A · {crossCurrent}</span>
          <label class="b">
            <span aria-hidden="true">B ·</span>
            <select aria-label="Next scene (B)" value={next} onchange={pickNext}>
              <option value="">next scene…</option>
              {#each show.scenes as s (s.name)}
                <option value={s.name}>{s.name}</option>
              {/each}
            </select>
          </label>
        </div>
        <input
          type="range"
          min="0"
          max="100"
          step="1"
          value={positions.show("cross", kept ?? moved ?? 0)}
          oninput={crossfade}
          aria-label={`Crossfade from ${crossCurrent} to ${next}`}
        />
      </div>
    {:else if control.kind === "Fader"}
      <!-- @req FR-1588, FR-1460 -->
      <div class="track">
        <input
          class="fader-vertical"
          type="range"
          min="0"
          max={travelOf(control)}
          step="1"
          value={level}
          disabled={missing || idle}
          aria-label={label}
          oninput={fade}
          {@attach fullOnDouble(() => normalOf(control))}
          style:background-image={markLine}
          style:--knob-stripe={stripe.colour}
        />
      </div>
    {:else if control.kind === "Knob"}
      <!-- @req FR-1589, FR-1287 -->
      <div class="dial">
        <svg viewBox="0 0 48 48" aria-hidden="true">
          <circle
            cx="24"
            cy="24"
            r="19"
            fill="var(--bg)"
            stroke="var(--line-strong)"
            stroke-width="4"
          ></circle>
          <circle
            cx="24"
            cy="24"
            r="19"
            fill="none"
            stroke="var(--kind)"
            stroke-width="4"
            stroke-dasharray={knob.arc}
            transform="rotate(135 24 24)"
            stroke-linecap="round"
          ></circle>
          <line
            x1="24"
            y1="24"
            x2={knob.x}
            y2={knob.y}
            stroke="var(--text)"
            stroke-width="3"
            stroke-linecap="round"
          ></line>
        </svg>
      </div>
    {:else if control.kind === "ColourPicker"}
      <!-- @req FR-404, FR-1244, FR-1446 -->
      <div class="wheelrow">
        <div class="wheelbox">
          <div
            class="area wheel"
            role="slider"
            tabindex="0"
            aria-label={`${label}: hue and saturation`}
            aria-valuenow={wheelPoint ? Math.round(wheelPoint.x * 100) : 50}
            onpointerdown={(e) => pointer(e, true)}
            onpointermove={(e) => pointer(e, true)}
            onpointerup={() => (dragging = false)}
            onpointercancel={() => (dragging = false)}
          >
            {#if wheelPoint}
              <span
                class="dot"
                style:left={`${wheelPoint.x * 100}%`}
                style:top={`${wheelPoint.y * 100}%`}
              ></span>
            {/if}
          </div>
        </div>
        {#each sidebars as part (part)}
          <label class="part strip-part">
            <input
              class="fader-vertical"
              type="range"
              min="0"
              max="255"
              step="1"
              value={extraShown[part] ?? 0}
              style:--fader-fill={MIXER_LOOK[part].colour}
              aria-label={part}
              oninput={(e) => setPart(part, e)}
            />
            <span class="letter" style:color={MIXER_LOOK[part].colour}>
              {MIXER_LOOK[part].letter}
            </span>
            <span class="mono level">{partPercent(extraShown[part] ?? 0)}</span>
          </label>
        {/each}
      </div>
    {:else if control.kind === "PositionPad"}
      <!-- @req FR-403 -->
      <div
        class="area pad"
        role="slider"
        tabindex="0"
        aria-label={`${label}: pan and tilt`}
        aria-valuenow={padPoint ? Math.round(padPoint.x * 100) : 50}
        onpointerdown={(e) => pointer(e, false)}
        onpointermove={(e) => pointer(e, false)}
      >
        <span class="cross-h" aria-hidden="true"></span>
        <span class="cross-v" aria-hidden="true"></span>
        <span
          class="dot"
          style:left={`${(padPoint?.x ?? 0.5) * 100}%`}
          style:top={`${(padPoint?.y ?? 0.5) * 100}%`}
        ></span>
      </div>
    {:else if control.kind === "GoboWheel"}
      <!-- @req FR-405 -->
      <div class="slots">
        {#each goboSlots(control, show, selection) as slot (slot)}
          <button
            type="button"
            class={{ on: slotChosen === slot }}
            aria-pressed={slotChosen === slot}
            onclick={() => {
              const m = goboMessage(control, show, selection, slot);
              if (m) send(m);
              slotChosen = slot;
            }}
          >
            {slot}
          </button>
        {:else}
          <small>{label}: no gobo wheel on its fixtures</small>
        {/each}
      </div>
    {:else if control.kind === "ColourMixer"}
      <!-- @req FR-407, FR-1447 -->
      <div class="channels">
        {#each parts as channel (channel)}
          <label class="strip-part">
            <input
              class="fader-vertical"
              type="range"
              min="0"
              max="255"
              step="1"
              value={mixShown[channel] ?? 0}
              style:--fader-fill={MIXER_LOOK[channel].colour}
              aria-label={channel}
              {@attach fullOnDouble()}
              oninput={(e) => setMix(channel, e)}
            />
            <span class="letter" style:color={MIXER_LOOK[channel].colour}>
              {MIXER_LOOK[channel].letter}
            </span>
            <!-- @req FR-1560 -->
            <span class="mono level pctvalue">{partPercent(mixShown[channel] ?? 0)}%</span>
            <span class="mono sub dmxsub">{mixShown[channel] ?? 0}</span>
          </label>
        {/each}
      </div>
    {:else if control.kind === "Positions"}
      <!-- @req FR-408 -->
      <div class="slots" style:--count={presetsOf(control).length}>
        {#each presetsOf(control) as preset, i (preset.name)}
          <button
            type="button"
            class={["preset", { on: active === i }]}
            aria-pressed={active === i}
            onclick={() => recall(i)}
          >
            <svg
              width="18"
              height="18"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2"
              aria-hidden="true"
            >
              <circle cx="12" cy="12" r="8"></circle><circle cx="12" cy="12" r="2"></circle>
              <path d="M12 2v4M12 18v4M2 12h4M18 12h4"></path>
            </svg>
            {preset.name}
          </button>
        {/each}
      </div>
    {/if}
  </LiveCard>
{/if}

<style>
  /* The bodies of the cards of LiveCard (FR-1430). */
  .scenelist {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  /* @req FR-1467 */
  .scenelist button {
    flex: none;
    border: 0;
    min-height: 0;
    padding: 4px 8px;
    font-weight: 700;
  }
  .scenelist button.on {
    box-shadow: inset 0 0 0 2px var(--white);
  }
  .scenelist button.blink {
    animation: scene-blink 1s steps(2, start) infinite;
  }
  @keyframes scene-blink {
    to {
      opacity: 0.45;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .scenelist button.blink {
      animation: none;
    }
  }
  /* @req FR-1457, FR-1458: never larger than the box it is drawn in. */
  .badge {
    box-sizing: border-box;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: min(32px, 100cqh);
    height: min(32px, 100cqh);
    border: 2px solid currentColor;
    border-radius: 7px;
    font-weight: 800;
    font-size: min(18px, 60cqh);
  }
  .drawing {
    width: auto;
    height: min(100%, 48px);
    aspect-ratio: 1;
  }
  small {
    font-size: var(--fs-label);
    color: var(--muted);
  }
  /* @req FR-1460: a slim track, a cap as wide as the body up to 56 px. */
  .track {
    flex: 1;
    min-height: 0;
    display: flex;
    justify-content: center;
    container-type: size;
  }
  .track input {
    --fader-knob-across: min(56px, 100cqw);
    --fader-fill: var(--kind);
    writing-mode: vertical-lr;
    direction: rtl;
    width: min(56px, 100cqw);
    height: 100%;
    min-height: 0;
    margin: 0;
    padding: 0;
    accent-color: var(--kind);
    cursor: ns-resize;
  }
  .dial {
    flex: 1;
    min-height: 0;
    display: flex;
    justify-content: center;
    container-type: size;
  }
  .dial svg {
    width: min(64px, 100cqw, 100cqh);
    height: min(64px, 100cqw, 100cqh);
    align-self: center;
  }
  .cross {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 4px;
  }
  .ab {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    font-weight: 700;
  }
  .ab .a {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  /* "B ·" beside the choice: a card one cell high has no room for it above. */
  .ab .b {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 4px;
    min-width: 0;
    white-space: nowrap;
    color: var(--kind);
  }
  .ab select {
    min-height: 0;
    height: 24px;
    padding: 0 4px;
    border: 0;
    background: transparent;
    color: var(--kind);
    font-size: 12px;
    font-weight: 700;
    max-width: 8rem;
  }
  .cross input {
    width: 100%;
    margin: 0;
    accent-color: var(--kind);
    --fader-fill: var(--kind);
  }
  .swatches,
  .slots {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: repeat(var(--count, 6), minmax(0, 1fr));
    grid-auto-rows: minmax(0, 1fr);
    gap: 6px;
  }
  .swatch {
    min-width: 0;
    min-height: 0;
    padding: 0;
    border-radius: 8px;
    border: 1px solid var(--line-strong);
    background: var(--swatch);
  }
  .swatch.chosen {
    border: 3px solid var(--white);
  }
  :global(.live.phone) .swatches {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
  .slots button {
    min-width: 0;
    min-height: 0;
    padding: 2px;
    border-radius: 8px;
    border: 1px solid var(--line-strong);
    background: var(--bg);
    font-size: 11px;
    font-weight: 600;
    overflow: hidden;
  }
  .slots button.on {
    border: 2px solid var(--kind);
    background: var(--accent-bg);
  }
  .slots .preset {
    flex-direction: column;
    gap: 2px;
    font-size: 13px;
    font-weight: 700;
  }
  .slots .preset.on {
    color: var(--text);
  }
  .slots .preset.on svg {
    color: var(--kind);
  }
  /* @req FR-1446, FR-1447 */
  .wheelrow {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: 6px;
  }
  .wheelbox {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    container-type: size;
  }
  .channels {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: 4px;
  }
  .channels .strip-part {
    flex: 1;
  }
  .strip-part {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    min-width: 0;
    min-height: 0;
    container-type: inline-size;
  }
  .part {
    flex: none;
    width: 26px;
  }
  .strip-part input {
    flex: 1;
    min-height: 0;
    height: 0;
    width: min(100%, 34px);
    margin: 0;
    padding: 0;
    writing-mode: vertical-lr;
    direction: rtl;
    --fader-knob-across: min(30px, 100cqw);
    --fader-knob-along: 12px;
  }
  .channels .pctvalue {
    font-size: var(--fs-label);
    font-weight: 700;
  }
  .channels .dmxsub {
    font-size: var(--fs-small);
  }
  .letter {
    font-size: 11px;
    font-weight: 800;
    line-height: 1;
  }
  .level {
    font-size: 10px;
    line-height: 1;
    color: var(--muted);
  }
  .area {
    box-sizing: border-box;
    position: relative;
    flex: 1;
    width: 100%;
    min-height: 0;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--bg);
    touch-action: none;
  }
  .cross-h,
  .cross-v {
    position: absolute;
    background: var(--line);
  }
  .cross-v {
    left: 50%;
    top: 0;
    bottom: 0;
    width: 1px;
  }
  .cross-h {
    top: 50%;
    left: 0;
    right: 0;
    height: 1px;
  }
  .area.wheel {
    flex: none;
    width: min(180px, 100cqw, 100cqh);
    height: min(180px, 100cqw, 100cqh);
    border-radius: 50%;
    background:
      radial-gradient(circle, var(--white) 0%, transparent 70%),
      conic-gradient(red, yellow, lime, cyan, blue, magenta, red);
  }
  .area .dot {
    position: absolute;
    width: 18px;
    height: 18px;
    margin: -9px 0 0 -9px;
    border-radius: 50%;
    background: var(--kind);
    pointer-events: none;
  }
  .area.wheel .dot {
    width: 16px;
    height: 16px;
    margin: -8px 0 0 -8px;
    background: transparent;
    border: 3px solid var(--white);
    box-shadow: 0 0 0 1px var(--black);
  }
  /* @req NFR-020: touch size for what is not a button; app.css covers buttons. */
  @media (pointer: coarse) {
    .channels label {
      flex: 1;
    }
    .part,
    .part input {
      min-height: var(--touch);
    }
    .channels input {
      width: min(100%, var(--touch));
      min-width: 34px;
    }
    /* @req NFR-020: 44 px to touch in a card one cell high, so the two rows
       lend their edges to each other; no ring, which the card would cut. */
    :global(.live.Crossfader .cardbody) {
      overflow: visible;
    }
    .cross {
      gap: 0;
    }
    .ab select {
      height: var(--touch);
      margin-block: -8px;
      box-shadow: none;
    }
    .cross input {
      margin-block: -8px;
    }
  }
</style>
