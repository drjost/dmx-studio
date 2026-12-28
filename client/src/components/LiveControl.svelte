<script lang="ts">
  import { onDestroy } from "svelte";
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
    positionMessage,
    derivedLevel,
    rememberedLevel,
    mixerChannels,
    mixerMessages,
    pickerMessages,
    pickerPartMessages,
    pickerParts,
    presetMessage,
    presetsOf,
    presetTable,
    isHeld,
    operateButton,
    releaseLater,
    SAVE_HOLD_MS,
    savesScene,
    rowColours,
    rowPressMessages,
    travelOf,
    xyMessages,
    type MixerChannel,
  } from "../lib/controls";
  import { cssColour } from "../lib/palettes";
  import {
    dial,
    isLinked,
    MIXER_LOOK,
    mixerColour,
    subText,
    valueText,
    wheelColour,
  } from "../lib/livecard";
  import { colourOf, labelOf, targetsOf } from "../lib/pages";
  import { channelMark } from "../lib/channelvalue";
  import { hueSaturation, remoteColour } from "../lib/groupcolour";
  import { linkMissing } from "../lib/controlpages";
  import { controlTag, recallSceneMessage, sceneMark, sceneSummary } from "../lib/scenes";
  import { scenesView } from "../lib/scenesview.svelte";
  import { useStripe } from "../lib/stripe.svelte";
  import { isDisplay } from "../lib/displays";
  import DisplayControl from "./DisplayControl.svelte";
  import ColourGrid from "./ColourGrid.svelte";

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
  // @req FR-902: the live colour in the knob of a fader.
  const stripe = useStripe(
    () => control,
    () => show,
    () => selection,
    () => send,
  );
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

  // Buttons (FR-399, FR-400, FR-1051): one that acts when it is let go is held.
  let held: boolean = $state(false);
  const saves = $derived(savesScene(control));
  const holds = $derived(!saves && isHeld(control));
  // @req FR-1065: a button that saves the scene acts after a hold of 1 s.
  let saving: ReturnType<typeof setTimeout> | undefined;
  let saved: boolean = $state(false);
  function startSave() {
    if (!saves || saving) return;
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
  const sub = $derived(subText(control, show));
  // @req FR-989, FR-846: a control may feed an effect input without a target.
  const idle = $derived(!isLinked(control, show));
  const lit = $derived(status !== "Go" && status !== "Off");
  /** The colour of the button state text and dot. */
  const stateText = $derived(
    saves && !show.buttons_save
      ? "Saving not allowed"
      : saved
        ? "Saved"
        : saves
          ? "Hold 1 s to save"
          : missing
            ? "Scene missing"
            : idle
              ? "Not linked"
              : behaviour === "Flash" && status === "Go"
                ? "Hold to flash"
                : status,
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
    scenesView.selected && (control.kind === "Fader" || control.kind === "Knob")
      ? controlTag(show, scenesView.selected, control.name)
      : null,
  );

  // Faders and knobs (FR-401, FR-402): the position moved here, else what devices see.
  let moved: number | undefined = $state();
  // What the fixtures show, else the position moved here until the server reports it, else the
  // position the server kept for every device (FR-401, FR-009).
  const kept = $derived(rememberedLevel(control, show));
  const level = $derived(derivedLevel(control, show, selection) ?? moved ?? kept ?? 0);
  $effect(() => {
    if (moved !== undefined && kept !== undefined && Math.abs(kept - moved) < 0.5)
      moved = undefined;
  });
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
  function setLevel(value: number) {
    moved = value;
    send(positionMessage(control, value));
    sendAll(levelMessages(control, show, selection, value));
  }
  function fade(event: Event) {
    setLevel(Number((event.target as HTMLInputElement).value));
  }

  // A knob is turned by dragging up and down: the full travel over 200 px (FR-1288).
  const KNOB_PIXELS = 200;
  const locked = $derived(missing || idle);
  let turning: { pointer: number; y: number; value: number; sent: number } | undefined;
  // @req FR-1288, FR-1289
  function grabKnob(event: PointerEvent) {
    if (event.button !== 0 || locked || turning) return;
    // No text selection and no scrolling; the focus is set by hand then.
    event.preventDefault();
    const card = event.currentTarget as HTMLElement;
    card.focus();
    card.setPointerCapture?.(event.pointerId);
    turning = { pointer: event.pointerId, y: event.clientY, value: level, sent: level };
  }
  // @req FR-1288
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
  // @req FR-1290: the keys of a fader, in percent of the travel.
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
    send(positionMessage(control, position));
    send({ type: "MoveCrossfader", crossfader: crossNumber, position });
  }
  function pickNext(event: Event) {
    const value = (event.target as HTMLSelectElement).value;
    moved = 0;
    send(positionMessage(control, 0));
    send({ type: "SetNextScene", crossfader: crossNumber, scene: value === "" ? null : value });
  }
  const next = $derived(show.crossfaders?.find((c) => c.number === crossNumber)?.next ?? "");

  // XY pad (FR-403) and colour picker (FR-404): a point in a square or a wheel.
  let point: { x: number; y: number } | undefined = $state();
  /** The colour last picked on this device (the small swatch beside the wheel). */
  let picked: string | undefined = $state();
  /** Whether the operator is dragging on the wheel right now. */
  let dragging = $state(false);
  // @req FR-726, FR-722: a picker on the colour of a group shows that colour.
  const remote = $derived(remoteColour(control, show));
  const wheelPoint = $derived.by(() => {
    if (!remote || dragging) return point;
    const { hue, saturation } = hueSaturation(remote);
    const angle = ((hue - 90) * Math.PI) / 180;
    return {
      x: 0.5 + (Math.cos(angle) * saturation) / 200,
      y: 0.5 + (Math.sin(angle) * saturation) / 200,
    };
  });
  const wheelSwatch = $derived(remote && !dragging ? cssColour(remote) : picked);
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
    picked = wheelColour(hue, radius);
    sendAll(pickerMessages(control, show, selection, Math.round(hue), Math.round(radius * 100)));
  }

  // Colour mixer (FR-407).
  let mix: Partial<Record<MixerChannel, number>> = $state({});
  function setMix(channel: MixerChannel, event: Event) {
    mix = { ...mix, [channel]: Number((event.target as HTMLInputElement).value) };
    sendAll(mixerMessages(control, show, selection, mix));
  }

  // @req FR-1244: white, amber and UV beside the colour wheel.
  let extra: Partial<Record<MixerChannel, number>> = $state({});
  function setPart(channel: MixerChannel, event: Event) {
    const value = Number((event.target as HTMLInputElement).value);
    extra = { ...extra, [channel]: value };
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
</script>

{#if isDisplay(control)}
  <!-- @req FR-907, FR-909 -->
  <DisplayControl {control} {show} {send} />
{:else}
  <div
    class={["live", control.kind, { missing, lit, framed: tag?.framed }]}
    style:--kind={colour}
    data-kind={control.kind}
  >
    <span class="strip" aria-hidden="true"></span>
    {#if tag}
      <span class="scenetag">{tag.text}</span>
    {/if}
    {#if control.kind === "Label"}
      <!-- @req FR-396 -->
      <div class="label-only">{label}</div>
    {:else if control.kind === "SceneList"}
      <!-- @req FR-1138, FR-1137 -->
      <div class="card scenelist" role="group" aria-label={label}>
        <span class="title">{label}</span>
        {#each listed as s (s.name)}
          {const mark = $derived(sceneMark(show, s.name))}
          <button
            type="button"
            class={{ on: mark !== "off", blink: mark === "modified" }}
            aria-pressed={mark !== "off"}
            title={sceneSummary(s)}
            onclick={() => send(recallSceneMessage(s.name))}
          >
            {s.name}
          </button>
        {/each}
      </div>
    {:else if control.kind === "ColourGrid"}
      <!-- @req FR-1161, FR-1163 -->
      <ColourGrid {control} {show} {selection} {send} />
    {:else if isRow}
      <!-- @req FR-954, FR-951 -->
      <div class="card" role="group" aria-label={label}>
        <span class="title">
          {label}
          {#if sub}<span class="sub">· {sub}</span>{/if}
        </span>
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
                chosenColour = c.name;
                sendAll(rowPressMessages(control, show, selection, c.name));
              }}
            ></button>
          {:else}
            <small>{label}: no colours</small>
          {/each}
        </div>
      </div>
    {:else if control.kind === "Button"}
      <!-- @req FR-393, FR-399, FR-400 -->
      <button
        type="button"
        class={["press", { blink: status === "Modified" }]}
        onclick={press}
        onpointerdown={(e) => {
          touched = true;
          hold(e);
        }}
        onpointerup={letGo}
        onpointerleave={() => (touched = false)}
        onpointercancel={letGo}
        onlostpointercapture={letGo}
        onkeydown={(e) => key(e, true)}
        onkeyup={(e) => key(e, false)}
        onblur={letGo}
        aria-disabled={missing || idle}
        aria-pressed={lit}
      >
        <span class="name">{label}</span>
        <span class="state">
          <span class={["dot", { run: status === "Running" }]} aria-hidden="true"></span>
          {stateText}
        </span>
        <span class="sub">{sub}</span>
      </button>
    {:else if crossfader}
      <!-- @req FR-116, FR-117 -->
      <div class="card cross">
        <div class="ab">
          <span class="a">A · {crossCurrent}</span>
          <span class="title">{label}</span>
          <label class="b">
            <span aria-hidden="true">B ·</span>
            <select aria-label="Next scene (B)" value={next} onchange={pickNext}>
              <option value="">next scene …</option>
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
          value={moved ?? kept ?? 0}
          oninput={crossfade}
          aria-label={`Crossfade from ${crossCurrent} to ${next}`}
        />
      </div>
    {:else if control.kind === "Fader"}
      <!-- @req FR-401 -->
      <label class="card slider vertical">
        <span class="name">{label}</span>
        <input
          class="fader-vertical"
          type="range"
          min="0"
          max={travelOf(control)}
          step="1"
          value={level}
          disabled={missing || idle}
          oninput={fade}
          style:background-image={markLine}
          style:--knob-stripe={stripe.colour}
        />
        <output class="value mono">
          {missing ? "Scene missing" : idle ? "Not linked" : valueText(control, level, true, show)}
          {#if mark !== undefined}<span class="sub">out {Math.round(mark)} %</span>{/if}
        </output>
        <span class="sub">{sub}</span>
      </label>
    {:else if control.kind === "Knob"}
      <!-- @req FR-402, FR-1287, FR-1289: the whole card is the knob, without a fader. -->
      <div
        class="card knob"
        role="slider"
        tabindex={locked ? -1 : 0}
        aria-label={label}
        aria-valuemin="0"
        aria-valuemax={travelOf(control)}
        aria-valuenow={Math.round(level)}
        aria-valuetext={missing ? "Scene missing" : valueText(control, level, false, show)}
        aria-disabled={locked}
        onpointerdown={grabKnob}
        onpointermove={turnKnob}
        onpointerup={freeKnob}
        onpointercancel={freeKnob}
        onlostpointercapture={freeKnob}
        onkeydown={keyKnob}
        oncontextmenu={(e) => e.preventDefault()}
      >
        <span class="name">
          {label}
          <span class="mono value">
            {missing ? "Scene missing" : idle ? "" : valueText(control, level, false, show)}
          </span>
        </span>
        <svg width="36" height="36" viewBox="0 0 48 48" aria-hidden="true">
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
    {:else if control.kind === "PositionPad" || control.kind === "ColourPicker"}
      <!-- @req FR-403, FR-404 -->
      <div class="card surface">
        <span class="title">
          {label}
          {#if sub}<span class="sub">· {sub}</span>{/if}
        </span>
        {#if control.kind === "ColourPicker"}
          <div class="wheelrow">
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
            {#if wheelSwatch}<span class="picked" style:background={wheelSwatch}></span>{/if}
          </div>
          <!-- @req FR-1244 -->
          {#each pickerParts(control) as part (part)}
            <label class="part">
              <span class="letter" style:color={MIXER_LOOK[part].colour}>
                {MIXER_LOOK[part].letter}
              </span>
              <input
                type="range"
                min="0"
                max="255"
                step="1"
                value={extra[part] ?? 0}
                style:accent-color={MIXER_LOOK[part].colour}
                aria-label={part}
                oninput={(e) => setPart(part, e)}
              />
              <span class="mono sub">{extra[part] ?? 0}</span>
            </label>
          {/each}
        {:else}
          <div
            class="area"
            role="slider"
            tabindex="0"
            aria-label={`${label}: pan and tilt`}
            aria-valuenow={point ? Math.round(point.x * 100) : 50}
            onpointerdown={(e) => pointer(e, false)}
            onpointermove={(e) => pointer(e, false)}
          >
            <span class="cross-h" aria-hidden="true"></span>
            <span class="cross-v" aria-hidden="true"></span>
            <span
              class="dot"
              style:left={`${(point?.x ?? 0.5) * 100}%`}
              style:top={`${(point?.y ?? 0.5) * 100}%`}
            ></span>
          </div>
        {/if}
      </div>
    {:else if control.kind === "GoboWheel"}
      <!-- @req FR-405 -->
      <div class="card" role="group" aria-label={label}>
        <span class="title">
          {label}
          {#if sub}<span class="sub">· {sub}</span>{/if}
        </span>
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
      </div>
    {:else if control.kind === "ColourMixer"}
      <!-- @req FR-407 -->
      <div class="card mixer" role="group" aria-label={label}>
        <span class="title">
          {label}
          <span class="sub">· {(control.mixer ?? "Rgb").replace("Uv", "+UV").toUpperCase()}</span>
          <span
            class="result"
            title="Resulting colour"
            style:background={mixerColour(mix)}
            style:box-shadow={`0 0 12px ${mixerColour(mix)}`}
          ></span>
        </span>
        <div class="channels">
          {#each mixerChannels(control.mixer ?? "Rgb") as channel (channel)}
            <label>
              <input
                class="fader-vertical"
                type="range"
                min="0"
                max="255"
                step="1"
                value={mix[channel] ?? 0}
                style:accent-color={MIXER_LOOK[channel].colour}
                style:--fader-fill={MIXER_LOOK[channel].colour}
                aria-label={channel}
                oninput={(e) => setMix(channel, e)}
              />
              <span class="letter" style:color={MIXER_LOOK[channel].colour}>
                {MIXER_LOOK[channel].letter}
              </span>
              <span class="mono sub">{mix[channel] ?? 0}</span>
            </label>
          {/each}
        </div>
      </div>
    {:else if control.kind === "Positions"}
      <!-- @req FR-408 -->
      <div class="card" role="group" aria-label={label}>
        <span class="title">
          {label}
          <span class="sub">
            · {sub} · {presetTable(control, show, selection, 0).length} fixtures
          </span>
        </span>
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
      </div>
    {/if}
  </div>
{/if}

<style>
  /* @req FR-1135, FR-1137 */
  .live.framed {
    outline: 2px solid var(--accent);
  }
  .scenetag {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    z-index: 1;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    padding: 0 4px;
    font-size: var(--fs-label);
    background: var(--surface-3);
    color: var(--accent);
    pointer-events: none;
  }
  .scenelist {
    overflow: auto;
    gap: 4px;
  }
  .scenelist button.on {
    border-color: var(--accent);
    color: var(--accent);
  }
  .blink {
    animation: scene-blink 1s steps(2, start) infinite;
  }
  @keyframes scene-blink {
    to {
      opacity: 0.45;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .blink {
      animation: none;
    }
  }
  /* One card per control (UI prototype 2, board Live, ADR-0090). */
  .live {
    position: relative;
    height: 100%;
    min-width: 0;
    display: flex;
    flex-direction: column;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--surface-2);
    overflow: hidden;
  }
  .live.lit {
    border: 2px solid var(--kind);
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--kind) 20%, transparent),
      var(--surface-2) 70%
    );
  }
  .live > :not(.strip) {
    flex: 1;
    min-width: 0;
    min-height: 0;
  }
  .strip {
    flex: none;
    height: 4px;
    background: var(--kind);
  }
  .missing .strip {
    background: repeating-linear-gradient(90deg, var(--danger-line) 0 6px, transparent 6px 10px);
  }
  .name {
    font-size: 13px;
    font-weight: 700;
    line-height: 1.2;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 100%;
  }
  .title {
    font-size: 13px;
    font-weight: 700;
    display: flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sub {
    font-size: var(--fs-label);
    font-weight: 500;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 100%;
  }
  .value {
    max-width: 100%;
    text-align: center;
    overflow-wrap: anywhere;
    line-height: 1.2;
    font-weight: 700;
    color: var(--kind);
    font-size: 15px;
  }
  small {
    font-size: var(--fs-label);
    color: var(--muted);
  }
  .label-only {
    display: flex;
    align-items: center;
    padding: 0 12px;
    font-size: 18px;
    font-weight: 800;
    letter-spacing: 0.02em;
    color: var(--kind);
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 10px;
    color: var(--text);
  }
  .press {
    height: 100%;
    flex-direction: column;
    align-items: flex-start;
    justify-content: space-between;
    gap: 2px;
    padding: 10px 12px;
    background: transparent;
    border: 0;
    border-radius: 0;
    text-align: left;
    white-space: normal;
  }
  .press .name {
    font-size: 15px;
  }
  .state {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-label);
    font-weight: 600;
    color: var(--muted);
  }
  .lit .state {
    color: var(--kind);
  }
  .state .dot {
    width: 8px;
    height: 8px;
    border-radius: 4px;
    background: var(--line-strong);
  }
  .lit .state .dot {
    background: var(--kind);
  }
  .state .dot.run {
    animation: run 1.2s ease-in-out infinite;
  }
  @keyframes run {
    0%,
    100% {
      opacity: 1;
    }
    50% {
      opacity: 0.35;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .state .dot.run {
      animation: none;
    }
  }
  .slider {
    align-items: center;
    gap: 6px;
    padding: 8px 4px;
  }
  .slider .name {
    text-align: center;
  }
  .slider.vertical input {
    flex: 1;
    writing-mode: vertical-lr;
    direction: rtl;
    height: auto;
    min-height: 0;
    width: var(--live-h);
    accent-color: var(--kind);
    --fader-fill: var(--kind);
  }
  .slider .sub {
    text-align: center;
  }
  .knob {
    align-items: center;
    justify-content: center;
    gap: 2px;
    padding: 4px;
    cursor: ns-resize;
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
  }
  .knob[aria-disabled="true"] {
    cursor: default;
    opacity: 0.55;
  }
  .knob .name {
    font-size: 12px;
  }
  .knob .value {
    font-size: 12px;
    font-weight: 600;
  }
  .cross {
    justify-content: center;
    padding: 8px 12px;
  }
  .ab {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    font-weight: 700;
  }
  .ab .title {
    color: var(--muted);
    font-size: 12px;
  }
  .ab .b {
    display: flex;
    align-items: center;
    gap: 4px;
    color: var(--kind);
  }
  .ab select {
    min-height: 0;
    height: 28px;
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
    accent-color: var(--kind);
    --fader-fill: var(--kind);
  }
  .swatches,
  .slots {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: repeat(var(--count, 6), minmax(0, 1fr));
    gap: 6px;
  }
  .slots {
    grid-template-columns: repeat(var(--count, 6), minmax(0, 1fr));
  }
  .swatch {
    min-height: var(--live-h);
    padding: 0;
    border-radius: 8px;
    border: 1px solid var(--line-strong);
    background: var(--swatch);
  }
  .swatch.chosen {
    border: 3px solid #fff;
  }
  .slots button {
    min-height: var(--live-h);
    padding: 2px;
    border-radius: 8px;
    border: 1px solid var(--line-strong);
    background: var(--bg);
    font-size: 11px;
    font-weight: 600;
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
  .part {
    display: flex;
    flex-direction: row;
    align-self: stretch;
    align-items: center;
    gap: 6px;
    min-height: 24px;
    flex: none;
  }
  .part input {
    flex: 1;
    min-width: 0;
  }
  /* The wheel gives room to the sliders under it. */
  .surface:has(.part) .area.wheel {
    min-height: 0;
  }
  .mixer .title {
    gap: 8px;
  }
  .result {
    margin-left: auto;
    width: 22px;
    height: 22px;
    border-radius: 11px;
    border: 1px solid var(--line-strong);
    flex: none;
  }
  .channels {
    flex: 1;
    min-height: 0;
    display: flex;
    justify-content: space-around;
    gap: 4px;
  }
  .channels label {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .channels input {
    flex: 1;
    min-height: 0;
    writing-mode: vertical-lr;
    direction: rtl;
    width: 34px;
    height: auto;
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
    .ab select {
      height: var(--touch);
    }
    /* "B ·" beside the choice: a card one cell high has no room for it above. */
    .ab .b {
      flex-direction: row;
    }
  }
  .letter {
    font-size: 12px;
    font-weight: 800;
  }
  .wheelrow {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .picked {
    width: 28px;
    height: 28px;
    border-radius: 6px;
    border: 1px solid var(--line-strong);
  }
  .area {
    position: relative;
    flex: 1;
    width: 100%;
    min-height: var(--live-h);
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
    height: 100%;
    max-height: 150px;
    aspect-ratio: 1;
    width: auto;
    border-radius: 50%;
    background:
      radial-gradient(circle, #fff 0%, transparent 70%),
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
    border: 3px solid #fff;
    box-shadow: 0 0 0 1px #000;
  }
</style>
