<script lang="ts">
  // The one card of a Live control (FR-1430, ADR-0151): the title at the top
  // left, "M" at the top right, the body in the middle, the description at the
  // bottom left and the value at the bottom right. Only the body differs.
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";
  import { fitValue, type Description, type Value } from "../lib/livecard";

  let {
    kind,
    title,
    colour,
    classes = {},
    description,
    value,
    mute,
    press,
    slider,
    look,
    onerow = false,
    symbol,
    children,
    tag,
  }: {
    kind: string;
    title: string;
    colour: string;
    classes?: Record<string, boolean | undefined>;
    description?: Description | undefined;
    value?: Value | undefined;
    /** Absent on displays and labels (FR-1432). */
    mute?: { muted: boolean; can: boolean; master?: boolean; toggle: () => void } | undefined;
    /** The handlers of a button, whose whole card is pressed. */
    press?: HTMLButtonAttributes | undefined;
    /** The whole frame of a knob is its vertical slider (FR-1287). */
    slider?:
      | {
          max: number;
          now: number;
          text: string;
          disabled: boolean;
          onpointerdown: (event: PointerEvent) => void;
          onpointermove: (event: PointerEvent) => void;
          onpointerup: (event: PointerEvent) => void;
          onpointercancel: (event: PointerEvent) => void;
          onlostpointercapture: (event: PointerEvent) => void;
          onkeydown: (event: KeyboardEvent) => void;
        }
      | undefined;
    /** The colours of a filled button (FR-1452 to FR-1455). */
    look?: { fill: string; ink: string; hatch: string | undefined } | undefined;
    /** A button one row high on the phone (FR-1458). */
    onerow?: boolean;
    /** The symbol of a button. */
    symbol?: Snippet | undefined;
    children?: Snippet | undefined;
    /** A tag of the Scenes panel over the card. */
    tag?: string | undefined;
  } = $props();

  // @req FR-1433, FR-1434: measured on the card.
  let width = $state(0);
  let fullWidth = $state(0);
  let shortWidth = $state(0);
  let dmxWidth = $state(0);
  const extra = $derived(value?.dmx ? dmxWidth + 4 : 0);
  const fitted = $derived(
    value ? fitValue(value, width, fullWidth + extra, shortWidth + extra) : undefined,
  );
  const usedWidth = $derived((fitted?.text === value?.full ? fullWidth : shortWidth) + extra);
  const hideDescription = $derived(
    fitted?.alone || (extra > 0 && width > 0 && usedWidth + 6 > width),
  );
  const labelOnly = $derived(kind === "Label");

  /** Reports the width of an element now and whenever it changes. */
  const measured = (report: (width: number) => void) => (element: HTMLElement) => {
    // Without a ResizeObserver, as in the tests, nothing is measured.
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => report(element.offsetWidth));
    observer.observe(element);
    return () => observer.disconnect();
  };
</script>

{#snippet heading()}
  <span class="cardtitle">{title}</span>
{/snippet}

{#snippet shown()}
  {#if value && fitted}
    <span class="val mono">
      {#if value.swatch}<span class="swatchmark" style:background={value.swatch}></span>{/if}
      {fitted.text}
    </span>
  {/if}
{/snippet}

<div
  class={[
    "live",
    kind,
    { ...classes, onerow, filled: !!look, mutable: !!mute, muted: mute?.muted },
  ]}
  style:--kind={colour}
  style:--ink={look?.ink}
  style:--glow={look?.fill}
  style:background-color={look?.fill}
  style:background-image={look?.hatch}
  data-kind={kind}
>
  {#if tag}
    <span class="scenetag">{tag}</span>
  {/if}
  <svelte:element
    this={press ? "button" : "div"}
    class={["frame", { press: !!press }]}
    role={press ? undefined : slider ? "slider" : "group"}
    aria-label={press ? undefined : title}
    aria-valuemin={slider ? 0 : undefined}
    aria-valuemax={slider?.max}
    aria-valuenow={slider?.now}
    aria-valuetext={slider?.text}
    aria-disabled={slider?.disabled}
    tabindex={slider ? (slider.disabled ? -1 : 0) : undefined}
    onpointerdown={slider?.onpointerdown}
    onpointermove={slider?.onpointermove}
    onpointerup={slider?.onpointerup}
    onpointercancel={slider?.onpointercancel}
    onlostpointercapture={slider?.onlostpointercapture}
    onkeydown={slider?.onkeydown}
    oncontextmenu={slider ? (event: MouseEvent) => event.preventDefault() : undefined}
    {...press}
  >
    <!-- @req FR-1431: the title on one line, cut with an ellipsis. -->
    <span class="cardtop">
      {#if onerow}
        <span class="rowsymbol">{@render symbol?.()}</span>
      {:else}
        {@render heading()}
      {/if}
    </span>
    {#if !onerow && !labelOnly}
      <span class="cardbody">
        {#if symbol}<span class="symbol">{@render symbol()}</span>{/if}
        {@render children?.()}
      </span>
    {/if}
    {#if !labelOnly}
      <span class="cardfoot" {@attach measured((w) => (width = w))}>
        {#if onerow}
          {@render heading()}
        {:else if !hideDescription}
          <span class={["desc", { default: !description?.own }]}>{description?.text ?? ""}</span>
        {/if}
        <!-- @req FR-1560 -->
        {#if value?.dmx}
          <span class="reading">
            {@render shown()}
            <small class="mono" {@attach measured((w) => (dmxWidth = w))}>{value.dmx}</small>
          </span>
        {:else}
          {@render shown()}
        {/if}
        {#if value}
          <span class="measure mono" aria-hidden="true">
            <span {@attach measured((w) => (fullWidth = w))}>{value.full}</span>
            <span {@attach measured((w) => (shortWidth = w))}>{value.short ?? value.full}</span>
          </span>
        {/if}
      </span>
    {/if}
  </svelte:element>
  {#if mute}
    <!-- @req FR-1432, FR-1463, FR-1466, FR-1591, FR-1478 -->
    {const hint = $derived(
      !mute.can
        ? "Mute is not available for this control yet"
        : mute.muted
          ? "Muted: press to unmute"
          : mute.master
            ? "Mute this master: it no longer dims"
            : "Mute this source: it leaves the mix",
    )}
    <!-- Some browsers show no tooltip on a disabled button: the wrapper has it too. -->
    <span class="mutewrap" title={hint}>
      <button
        type="button"
        class="mute"
        aria-label={`Mute ${title}`}
        aria-pressed={mute.muted}
        disabled={!mute.can}
        title={hint}
        onclick={mute.toggle}
      >
        M
      </button>
    </span>
  {/if}
</div>

<style>
  /* @req FR-1287, FR-1289 */
  .live.Knob .frame {
    cursor: ns-resize;
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
  }
  .live.Knob .frame[aria-disabled="true"] {
    cursor: default;
  }
  /* @req FR-1430, FR-1461 */
  .live {
    position: relative;
    height: 100%;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--surface-2);
    color: var(--text);
    overflow: hidden;
  }
  .live.missing {
    border: 2px dashed var(--danger-line);
  }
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
  .frame {
    flex: 1;
    min-width: 0;
    min-height: 0;
    width: 100%;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    justify-content: flex-start;
    gap: 4px;
    padding: 6px 8px;
  }
  button.frame {
    border: 0;
    border-radius: 0;
    background: transparent;
    color: inherit;
    text-align: left;
    white-space: normal;
    font-weight: 400;
    touch-action: manipulation;
  }
  .cardtop,
  .cardfoot {
    flex: none;
    display: flex;
    min-width: 0;
  }
  .cardtop {
    align-items: center;
    min-height: 20px;
  }
  /* The title leaves the "M" free. */
  .live.mutable .cardtop {
    padding-right: 28px;
  }
  .cardtitle {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 13px;
    font-weight: 700;
    line-height: 1.2;
  }
  .cardbody {
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .cardfoot {
    position: relative;
    align-items: baseline;
    gap: 6px;
    min-height: 16px;
    font-size: var(--fs-label);
    line-height: 1.3;
  }
  .desc {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .desc.default {
    font-style: italic;
    color: var(--muted);
  }
  .reading {
    display: flex;
    align-items: baseline;
    justify-content: flex-end;
    column-gap: 4px;
    flex: none;
    max-width: 100%;
    margin-left: auto;
  }
  .reading small {
    font-size: 0.78em;
    color: var(--muted);
    white-space: nowrap;
  }
  .val {
    flex: none;
    margin-left: auto;
    white-space: nowrap;
    font-weight: 700;
    color: var(--kind);
  }
  .swatchmark {
    display: inline-block;
    width: 9px;
    height: 9px;
    margin-right: 3px;
    border-radius: 50%;
    border: 1px solid var(--line-strong);
  }
  .measure {
    position: absolute;
    top: 0;
    left: 0;
    visibility: hidden;
    pointer-events: none;
    white-space: nowrap;
    font-weight: 700;
    height: 0;
    overflow: hidden;
  }
  .measure span {
    display: inline-block;
  }
  .live.Label .cardtop {
    flex: 1;
  }
  .live.Label .cardtitle {
    text-align: center;
    font-size: 18px;
    font-weight: 800;
    letter-spacing: 0.02em;
    color: var(--kind);
  }
  .mutewrap {
    position: absolute;
    top: 6px;
    right: 6px;
    z-index: 2;
    display: flex;
  }
  .mute {
    width: 24px;
    height: 20px;
    min-height: 0;
    padding: 0;
    border-radius: 6px;
    font-size: 11px;
    font-weight: 800;
    background: var(--surface-3);
    color: var(--muted);
  }
  /* @req NFR-020: the hit area is larger than the drawing. */
  @media (pointer: coarse) {
    .mute::after,
    .mutewrap::after {
      content: "";
      position: absolute;
      inset: -12px -10px;
    }
  }
  .mute[aria-pressed="true"] {
    background: var(--warn);
    border-color: var(--warn);
    color: var(--warn-ink);
  }
  .mute:disabled {
    opacity: 0.4;
    /* The pointer reaches the wrapper, which shows the hint. */
    pointer-events: none;
  }
  /* @req FR-1463: the frame and the "M" stay at full strength. */
  .live.muted .cardbody,
  .live.muted .cardtitle,
  .live.muted .cardfoot {
    opacity: 0.45;
  }
  /* @req FR-1452, FR-1455: one ink for everything on a filled button. */
  .live.filled {
    color: var(--ink);
  }
  .live.filled .desc,
  .live.filled .val,
  .live.filled .symbol,
  .live.filled .rowsymbol {
    color: var(--ink);
  }
  .live.filled .mute:not([aria-pressed="true"]) {
    background: transparent;
    border-color: var(--ink);
    color: var(--ink);
  }
  /* @req FR-1454 */
  .live.filled.on {
    box-shadow:
      inset 0 0 0 2px var(--white),
      0 0 12px var(--glow);
  }
  .live.filled.pushed {
    box-shadow:
      inset 0 0 0 2px var(--white),
      inset 0 4px 10px color-mix(in srgb, var(--black) 50%, transparent);
    transform: translateY(1px);
  }
  .symbol {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    container-type: size;
  }
  .rowsymbol {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 20px;
    width: 20px;
    container-type: size;
  }
  /* @req FR-1137 */
  .live.blink {
    animation: scene-blink 1s steps(2, start) infinite;
  }
  @keyframes scene-blink {
    to {
      opacity: 0.45;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .live.blink {
      animation: none;
    }
  }
</style>
