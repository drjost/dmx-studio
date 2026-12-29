<script lang="ts">
  // The colour, on colour and symbols of a button in its properties
  // (FR-1452, FR-1456, FR-1457, ADR-0152).
  import type { ButtonSymbol } from "../protocol/ButtonSymbol";
  import type { Control } from "../protocol/Control";
  import type { ControlColour } from "../protocol/ControlColour";
  import { isHex, SYMBOLS, fillColour } from "../lib/buttonlook";
  import { onState } from "../lib/livecard";
  import { cssColour, hsvToRgb } from "../lib/palettes";
  import { COLOURS } from "../lib/pages";

  let {
    control,
    onchange,
  }: {
    control: Control;
    onchange: (change: Partial<Control>) => void;
  } = $props();

  const NAMES = Object.keys(COLOURS) as ControlColour[];
  const symbols = [...(Object.keys(SYMBOLS) as ButtonSymbol[]), "Number" as ButtonSymbol];
  const WORDS: Record<ButtonSymbol, string> = {
    Play: "Play",
    Stop: "Stop",
    Pause: "Pause",
    Blackout: "Blackout",
    Strobe: "Strobe",
    Star: "Star",
    Fog: "Fog",
    Bulb: "Light bulb",
    Left: "Arrow left",
    Right: "Arrow right",
    Number: "Number badge",
  };

  // A control colour of an older control is its fill until another is chosen.
  const fill = $derived(control.fill ?? control.colour);
  const off = (value: string | undefined) => onchange({ fill: value, colour: undefined });
  const on = (value: string | undefined) => onchange({ on_fill: value });
  const hasOn = $derived(onState(control));
  const badged = $derived(control.symbol === "Number" || control.on_symbol === "Number");

  function typed(event: Event, apply: (value: string) => void) {
    const input = event.target as HTMLInputElement;
    const text = input.value.trim();
    if (isHex(text)) apply(text.toUpperCase());
    else input.value = "";
  }

  /** The colour under a point of the wheel: its angle is the hue, its distance the saturation. */
  function wheel(event: PointerEvent, apply: (value: string) => void) {
    if (event.type === "pointerdown") {
      (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    } else if (event.buttons === 0) return;
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const dx = (event.clientX - box.left) / box.width - 0.5;
    const dy = (event.clientY - box.top) / box.height - 0.5;
    const h = ((Math.atan2(dy, dx) * 180) / Math.PI + 450) % 360;
    apply(cssColour(hsvToRgb({ h, s: Math.min(1, Math.hypot(dx, dy) * 2), v: 1 })).toUpperCase());
  }

  function symbolChosen(event: Event, key: "symbol" | "on_symbol") {
    const value = (event.target as HTMLSelectElement).value;
    onchange({ [key]: value === "" ? undefined : (value as ButtonSymbol) });
  }

  function badge(event: Event) {
    const value = Math.round(Number((event.target as HTMLInputElement).value));
    onchange({ badge: Math.min(99, Math.max(1, value || 1)) });
  }
</script>

{#snippet chooser(prefix: string, chosen: string | undefined, apply: (v: string) => void)}
  <div class="swatches">
    {#each NAMES as c (c)}
      <button
        type="button"
        class="swatch"
        style:--swatch={COLOURS[c]}
        aria-label={`${prefix}${c}`}
        aria-pressed={chosen === c}
        onclick={() => apply(c)}
      ></button>
    {/each}
  </div>
  <div class="own">
    <input
      type="text"
      class="mono"
      placeholder="#RRGGBB"
      maxlength="7"
      aria-label={prefix === "" ? "Colour as hex" : "On colour as hex"}
      value={chosen?.startsWith("#") ? chosen : ""}
      onchange={(e) => typed(e, apply)}
    />
    <span class="chip" style:background={fillColour(chosen)}></span>
    <div
      class="wheel"
      role="slider"
      tabindex="0"
      aria-label={prefix === "" ? "Colour wheel" : "On colour wheel"}
      aria-valuenow="0"
      onpointerdown={(e) => wheel(e, apply)}
      onpointermove={(e) => wheel(e, apply)}
    ></div>
  </div>
{/snippet}

<div class="field" role="group" aria-label="Colour">
  <span>Colour</span>
  <button type="button" class="auto" aria-pressed={!fill} onclick={() => off(undefined)}>
    Auto
  </button>
  {@render chooser("", fill, off)}
</div>

{#if hasOn}
  <div class="field" role="group" aria-label="On colour">
    <span>On colour</span>
    <button
      type="button"
      class="auto"
      aria-pressed={!control.on_fill}
      onclick={() => on(undefined)}
    >
      Automatic
    </button>
    {@render chooser("On ", control.on_fill, on)}
  </div>
{/if}

<label class="field">
  Off symbol
  <select
    aria-label="Off symbol"
    value={control.symbol ?? ""}
    onchange={(e) => symbolChosen(e, "symbol")}
  >
    <option value="">None</option>
    {#each symbols as s (s)}
      <option value={s}>{WORDS[s]}</option>
    {/each}
  </select>
</label>
{#if hasOn}
  <label class="field">
    On symbol
    <select
      aria-label="On symbol"
      value={control.on_symbol ?? ""}
      onchange={(e) => symbolChosen(e, "on_symbol")}
    >
      <option value="">Same as off</option>
      {#each symbols as s (s)}
        <option value={s}>{WORDS[s]}</option>
      {/each}
    </select>
  </label>
{/if}
{#if badged}
  <label class="field">
    Badge number
    <input
      type="number"
      class="mono"
      min="1"
      max="99"
      aria-label="Badge number"
      value={control.badge ?? 1}
      onchange={badge}
    />
  </label>
{/if}

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: var(--fs-small);
    font-weight: 600;
    color: var(--muted);
  }
  .field select,
  .field input {
    font-size: var(--fs);
    font-weight: 400;
  }
  .swatches {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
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
    border: 3px solid var(--white);
  }
  .auto {
    min-height: 36px;
    font-size: 12px;
  }
  .auto[aria-pressed="true"] {
    border: 2px solid var(--white);
  }
  .own {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .own input {
    flex: 1;
    min-width: 0;
  }
  .chip {
    width: 32px;
    height: 32px;
    border-radius: 6px;
    border: 1px solid var(--line-strong);
  }
  .wheel {
    width: 72px;
    height: 72px;
    flex: none;
    border-radius: 50%;
    background:
      radial-gradient(circle, var(--white) 0%, transparent 70%),
      conic-gradient(red, yellow, lime, cyan, blue, magenta, red);
    touch-action: none;
    cursor: crosshair;
  }
</style>
