<script lang="ts">
  // The right of the page bar while the Session page is shown (board Session):
  // the bar and beat counter, the tempo and the launch quantisation.
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { Quantise } from "./protocol/Quantise";
  import type { State } from "./protocol/State";
  import {
    BEATS_PER_BAR,
    QUANTISE_OPTIONS,
    barAndBeat,
    beatNow,
    quantiseMessage,
    refreshMs,
    sessionOf,
    tempoMessage,
    tempoOf,
  } from "./lib/session";

  let { show, send }: { show: State; send: (message: ClientMessage) => void } = $props();

  const session = $derived(sessionOf(show));
  const bpm = $derived(tempoOf(show));

  // @req NFR-051
  const reduced =
    typeof window !== "undefined" && typeof window.matchMedia === "function"
      ? window.matchMedia("(prefers-reduced-motion: reduce)").matches
      : false;

  let now = $state(Date.now());
  $effect(() => {
    const every = refreshMs(bpm, reduced);
    if (every === "frame") {
      let id = 0;
      const step = () => {
        now = Date.now();
        id = requestAnimationFrame(step);
      };
      id = requestAnimationFrame(step);
      return () => cancelAnimationFrame(id);
    }
    const id = setInterval(() => (now = Date.now()), every);
    return () => clearInterval(id);
  });

  // @req FR-455
  const position = $derived(barAndBeat(beatNow(session, bpm, now)));

  function setTempo(event: Event) {
    const message = tempoMessage(Number((event.target as HTMLInputElement).value));
    if (message) send(message);
  }
  function setQuantise(event: Event) {
    send(quantiseMessage((event.target as HTMLSelectElement).value as Quantise));
  }
</script>

<!-- @req FR-455, NFR-051 -->
<div class="beat" aria-label="Bar {position.bar}, beat {position.beat}">
  <span class="count mono">bar {position.bar}</span>
  {#each { length: BEATS_PER_BAR } as _, i (i)}
    <span class={["square", { on: position.beat === i + 1, first: i === 0 }]}></span>
  {/each}
</div>
<label class="field">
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
<!-- @req FR-444 -->
<label class="field">
  Launch
  <select value={session.quantise} aria-label="Launch quantisation" onchange={setQuantise}>
    {#each QUANTISE_OPTIONS as option (option.value)}
      <option value={option.value}>{option.label}</option>
    {/each}
  </select>
</label>

<style>
  .beat {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 40px;
    box-sizing: border-box;
    padding: 0 10px;
    border-radius: 8px;
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .count {
    width: 44px;
    white-space: nowrap;
    font-size: 13px;
    color: var(--muted);
  }
  .square {
    width: 12px;
    height: 12px;
    border-radius: 3px;
    background: var(--line);
  }
  .square.on {
    background: var(--accent-text);
  }
  .square.first.on {
    background: var(--warn);
  }
  .field {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    font-weight: 600;
    color: var(--muted);
  }
  .field input {
    width: 64px;
  }
</style>
