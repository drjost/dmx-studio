<script lang="ts">
  // The colour editor below a palette in Edit (FR-942): saturation and
  // brightness square, hue slider, hex and RGB, the name of the colour and
  // its deletion. Every change is sent at once.
  import { untrack } from "svelte";
  import type { Rgb } from "../protocol/Rgb";
  import { cssColour, hsvToRgb, rgbToHsv } from "../lib/palettes";
  import type { Hsv } from "../lib/palettes";

  let {
    name,
    colour,
    start,
    error,
    onrgb,
    onrename,
    ondone,
    ondelete,
    onremove,
  }: {
    name: string;
    /** The colour of this palette; null while it lacks the name. */
    colour: Rgb | null;
    /** What a missing colour starts from. */
    start: Rgb;
    /** Why the last name was not taken. */
    error: string;
    onrgb: (colour: Rgb) => void;
    onrename: (input: HTMLInputElement) => void;
    ondone: () => void;
    ondelete: () => void;
    onremove: () => void;
  } = $props();

  // The hue is kept here: red, green and blue of grey or black have none.
  let hsv: Hsv = $state(untrack(() => rgbToHsv(colour ?? start)));
  const rgb = $derived(hsvToRgb(hsv));
  const css = $derived(cssColour(rgb));
  const pure = $derived(cssColour(hsvToRgb({ h: hsv.h, s: 1, v: 1 })));

  // @req FR-942
  function set(change: Partial<Hsv>) {
    hsv = { ...hsv, ...change };
    onrgb(hsvToRgb(hsv));
  }

  const unit = (v: number) => Math.min(1, Math.max(0, v));

  function square(event: PointerEvent) {
    const target = event.currentTarget as HTMLElement;
    if (event.type === "pointerdown") target.setPointerCapture(event.pointerId);
    else if (event.buttons === 0) return;
    const box = target.getBoundingClientRect();
    set({
      s: unit((event.clientX - box.left) / box.width),
      v: 1 - unit((event.clientY - box.top) / box.height),
    });
  }

  function key(event: KeyboardEvent) {
    const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[
      event.key
    ];
    if (!step) return;
    event.preventDefault();
    set({ s: unit(hsv.s + step[0]! * 0.02), v: unit(hsv.v + step[1]! * 0.02) });
  }
</script>

<div class="editor" role="group" aria-label="Colour editor">
  <div class="row">
    <span class="chip" style:background={colour ? css : undefined}></span>
    <input
      class="name"
      aria-label="Name of the colour"
      value={name}
      onchange={(e) => onrename(e.currentTarget)}
      onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()}
    />
    <button type="button" class="tool" onclick={ondone}>Done</button>
  </div>
  {#if error}<p class="problem" role="alert">{error}</p>{/if}
  <div
    class="square"
    role="slider"
    tabindex="0"
    aria-label="Saturation and brightness"
    aria-valuemin="0"
    aria-valuemax="100"
    aria-valuenow={Math.round(hsv.s * 100)}
    aria-valuetext={`Saturation ${Math.round(hsv.s * 100)}%, brightness ${Math.round(hsv.v * 100)}%`}
    style:--pure={pure}
    onpointerdown={square}
    onpointermove={square}
    onkeydown={key}
  >
    <span style:left={`${hsv.s * 100}%`} style:top={`${(1 - hsv.v) * 100}%`}></span>
  </div>
  <label>
    Hue
    <input
      type="range"
      min="0"
      max="359"
      value={Math.round(hsv.h)}
      oninput={(e) => set({ h: Number(e.currentTarget.value) })}
    />
  </label>
  <div class="values">
    <span>Hex</span>
    <span class="mono hex">{css}</span>
    <span class="rgb">
      R {Math.round(rgb.red)} · G {Math.round(rgb.green)} · B {Math.round(rgb.blue)}%
    </span>
  </div>
  <p class="note">
    {#if !colour}This palette lacks “{name}”: pick a colour to add it.
    {/if}Scenes, effects and controls refer to “{name}”. Renaming it here renames it in every
    palette, so a switch of the master palette still finds it.
  </p>
  <div class="foot">
    <button type="button" class="tool danger" onclick={onremove}>
      Remove name from all palettes
    </button>
    <button type="button" class="tool danger" disabled={!colour} onclick={ondelete}>
      Delete colour
    </button>
  </div>
</div>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px;
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: 8px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .chip {
    width: 44px;
    height: 44px;
    flex: none;
    border-radius: 6px;
    background: repeating-linear-gradient(45deg, var(--surface-3) 0 6px, var(--surface) 6px 12px);
  }
  .name {
    flex: 1;
    height: 36px;
  }
  .square {
    position: relative;
    height: 110px;
    border-radius: 6px;
    background:
      linear-gradient(to top, var(--black), transparent),
      linear-gradient(to right, var(--white), var(--pure));
    touch-action: none;
    cursor: crosshair;
  }
  .square span {
    position: absolute;
    width: 16px;
    height: 16px;
    margin: -8px 0 0 -8px;
    box-sizing: border-box;
    border: 2px solid var(--white);
    border-radius: 8px;
    box-shadow: 0 0 0 1px var(--black);
    pointer-events: none;
  }
  label {
    gap: 4px;
    font-weight: 400;
  }
  input[type="range"] {
    width: 100%;
  }
  .values {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .hex {
    padding: 6px 8px;
    color: var(--text);
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: 6px;
  }
  .rgb {
    margin-left: 8px;
  }
  .note {
    margin: 0;
    font-size: var(--fs-small);
    line-height: 1.5;
    color: var(--muted);
  }
  .problem {
    margin: 0;
    font-size: var(--fs-small);
  }
  .foot {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
  }
  .tool {
    min-height: 34px;
    padding: 0 12px;
    border-color: var(--line-strong);
    background: transparent;
    color: var(--label);
    font-weight: 400;
  }
  .tool.danger {
    border-color: var(--danger-line);
    color: var(--danger);
  }
</style>
