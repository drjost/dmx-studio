<script lang="ts">
  // A swatch of a colour that opens the colour picker of the browser
  // (FR-724, FR-725). The input lies invisibly over the swatch, so that it
  // can open on another colour than the swatch shows.
  import type { Rgb } from "../protocol/Rgb";
  import { rgbOf } from "../lib/palettes";

  let {
    colour,
    value,
    label,
    onpick,
    size = 22,
  }: {
    /** The colour of the swatch, as CSS. */
    colour: string;
    /** The colour the picker opens with, `#rrggbb`. */
    value: string;
    label: string;
    onpick: (colour: Rgb) => void;
    size?: number;
  } = $props();
</script>

<label class="colourswatch" style={`width: ${size}px; height: ${size}px`} title={label}>
  <span style={`background: ${colour}`}></span>
  <input
    type="color"
    aria-label={label}
    {value}
    oninput={(e) => onpick(rgbOf(e.currentTarget.value))}
  />
</label>

<style>
  .colourswatch {
    position: relative;
    display: block;
    flex-shrink: 0;
    border-radius: 50%;
    cursor: pointer;
  }
  .colourswatch:focus-within {
    outline: 2px solid var(--accent, #4f9dff);
    outline-offset: 2px;
  }
  span {
    position: absolute;
    inset: 0;
    border-radius: 50%;
    border: 2px solid var(--b-line-2, var(--line-strong));
    box-sizing: border-box;
  }
  input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    min-height: 0;
    margin: 0;
    padding: 0;
    border: 0;
    opacity: 0;
    cursor: pointer;
  }
</style>
