<script lang="ts">
  // BPM, tap tempo and launch quantisation, opened from the menu of the Live
  // view bar since the Session bar is hidden (FR-1263, Q-641); on the phone
  // inside a bottom sheet, which brings its own title and close button.
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { Quantise } from "../protocol/Quantise";
  import type { State } from "../protocol/State";
  import { QUANTISE_OPTIONS, quantiseMessage, sessionOf, tempoMessage } from "../lib/session";
  import { createShowTap, tapTempoMessage } from "../lib/tempo";

  let {
    show,
    send,
    onclose,
    sheet = false,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    onclose: () => void;
    /** Inside a phone sheet: no popover frame and no close button of its own. */
    sheet?: boolean;
  } = $props();

  const bpm = $derived(show.show_tempo ?? 120);
  const taps = createShowTap();

  function setTempo(event: Event) {
    const message = tempoMessage(Number((event.target as HTMLInputElement).value));
    if (message) send(message);
  }
  function tap() {
    const message = tapTempoMessage(taps.tap(performance.now()), bpm);
    if (message) send(message);
  }
  function setQuantise(event: Event) {
    send(quantiseMessage((event.target as HTMLSelectElement).value as Quantise));
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

<!-- @req FR-1263, FR-444 -->
<div class={["tempo", { sheet }]} role={sheet ? "group" : "dialog"} aria-label="Tempo and launch">
  <div class="line">
    <label>
      BPM
      <input
        type="number"
        min="40"
        max="240"
        step="1"
        class="mono"
        value={Math.round(bpm)}
        aria-label="Tempo in beats per minute"
        onchange={setTempo}
      />
    </label>
    <button type="button" onclick={tap}>Tap</button>
  </div>
  <label>
    Launch
    <select
      value={sessionOf(show).quantise}
      aria-label="Launch quantisation"
      onchange={setQuantise}
    >
      {#each QUANTISE_OPTIONS as option (option.value)}
        <option value={option.value}>{option.label}</option>
      {/each}
    </select>
  </label>
  {#if !sheet}
    <button type="button" aria-label="Close tempo and launch" onclick={onclose}>Close</button>
  {/if}
</div>

<style>
  .tempo {
    position: absolute;
    top: 60px;
    right: 16px;
    z-index: 30;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    background: var(--surface-2);
    border: 1px solid var(--control-line);
    border-radius: var(--radius);
  }
  .tempo.sheet {
    position: static;
    padding: 0;
    background: none;
    border: none;
  }
  .line,
  label {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  label {
    font-size: 13px;
    font-weight: 600;
    color: var(--muted);
  }
  input {
    width: 72px;
  }
</style>
