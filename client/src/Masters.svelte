<script lang="ts">
  // The masters (ADR-0063, look ADR-0090): grand master, Blackout and Freeze in the top bar
  // of the wide layout (FR-553); with Stop all and Tap in the masters bar of
  // the phone (FR-503) and its strip on the right of a sideways phone
  // (FR-552); with the speed master in the fixed strip of Live (FR-380).
  // Tap sets the one show tempo (FR-381).
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { State } from "./protocol/State";
  import { blackoutMessage, freezeMessage, grandMasterMessage, stopAllMessages } from "./lib/shell";
  import { createShowTap, tapTempoMessage, tempoText } from "./lib/tempo";
  import { sessionActive, stopAllMessage } from "./lib/session";

  let {
    show,
    send,
    place,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    place: "top" | "bar" | "right" | "strip";
  } = $props();

  const taps = createShowTap();
  const full = $derived(place !== "top");
  const running = $derived((show.animations?.length ?? 0) + (sessionActive(show) ? 1 : 0));

  // @req FR-202
  function setGrandMaster(event: Event) {
    send(grandMasterMessage(Number((event.target as HTMLInputElement).value)));
  }

  // @req FR-503, FR-142, FR-451
  function stopAll() {
    for (const message of stopAllMessages(show)) send(message);
    if (sessionActive(show)) send(stopAllMessage());
  }

  // @req FR-503, FR-381
  function tap() {
    const message = tapTempoMessage(taps.tap(performance.now()), show.show_tempo ?? 120);
    if (message) send(message);
  }

  // @req FR-106
  function setSpeed(event: Event) {
    send({ type: "SetSpeedMaster", level: Number((event.target as HTMLInputElement).value) });
  }
</script>

<!-- @req FR-026, FR-028, FR-202, FR-203, FR-503, FR-552, FR-553, FR-380 -->
<div class={["masters", place]} role="group" aria-label="Masters">
  <label class={["master", { lowered: show.grand_master < 100 }]}>
    <span class="gm">GM <span class="mono value">{Math.round(show.grand_master)}%</span></span>
    <input
      type="range"
      min="0"
      max="100"
      step="1"
      value={show.grand_master}
      aria-label="Grand master"
      oninput={setGrandMaster}
    />
  </label>
  <button
    type="button"
    class={["freeze", { on: show.frozen }]}
    aria-pressed={show.frozen}
    onclick={() => send(freezeMessage(show))}
  >
    Freeze
  </button>
  <button
    type="button"
    class={["blackout", { on: show.blackout }]}
    aria-pressed={show.blackout}
    onclick={() => send(blackoutMessage(show))}
  >
    Blackout
  </button>
  {#if full}
    <button type="button" class="plain" disabled={running === 0} onclick={stopAll}>
      Stop all
    </button>
    <button
      type="button"
      class="plain tap"
      onclick={tap}
      title="Tap the show tempo"
      aria-label={`Tap the show tempo, now ${tempoText(show.show_tempo)}`}
    >
      Tap
      {#if place === "strip" || place === "right"}<small>{tempoText(show.show_tempo)}</small>{/if}
    </button>
  {/if}
  {#if place === "strip"}
    <label class="master">
      <span>Speed {Math.round(show.speed_master ?? 100)} %</span>
      <input
        type="range"
        min="0"
        max="200"
        step="1"
        value={show.speed_master ?? 100}
        aria-label="Speed master"
        oninput={setSpeed}
      />
    </label>
  {/if}
</div>

<style>
  /* @req NFR-057: masters keep 44 px also with a mouse. */
  .masters {
    display: flex;
    align-items: center;
    gap: var(--gap);
    --control-h: var(--live-h);
  }
  .masters button {
    min-height: var(--live-h);
    min-width: var(--live-h);
    padding: 0 16px;
    font-weight: 600;
  }
  /* Freeze is blue, Blackout red, as in the prototype (ADR-0090). */
  .freeze {
    border-color: var(--accent-line);
    color: var(--accent-bright);
    background: var(--accent-bg);
  }
  .blackout {
    border-color: var(--danger-line);
    color: var(--danger);
    background: var(--danger-bg);
    font-weight: 700;
  }
  .freeze.on {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-ink);
  }
  .blackout.on {
    background: #8a2e2e;
    border-color: var(--danger);
    color: #fff;
  }
  .master {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 2px;
    font-size: var(--fs-label);
    font-weight: 600;
    color: var(--muted);
  }
  .master .gm {
    white-space: nowrap;
  }
  .master .value {
    color: var(--warn);
    font-weight: 600;
  }
  /* In the top bar the grand master is one pill: label, slider, value. */
  .masters.top .master {
    flex-direction: row;
    align-items: center;
    gap: 8px;
    box-sizing: border-box;
    height: var(--live-h);
    padding: 0 14px;
    background: var(--surface-2);
    border: 1px solid var(--control-line);
    border-radius: var(--radius);
    color: var(--text);
    font-size: var(--fs-button);
  }
  .masters.top .master input {
    width: 96px;
    height: 24px;
    accent-color: var(--warn);
  }
  .tap {
    flex-direction: column;
    gap: 0;
  }
  .tap small {
    font-size: var(--fs-label);
    font-weight: 400;
    font-variant-numeric: tabular-nums;
  }
  .master.lowered {
    color: var(--warn);
  }
  .masters.top .master.lowered {
    border-color: var(--warn);
  }

  /* Phone: a bar above the tabs. */
  .bar {
    padding: 4px var(--gap);
    background: var(--surface);
    border-top: 1px solid var(--line);
  }
  .bar {
    min-width: 0;
  }
  .bar .master {
    flex: 1 1 0;
    min-width: 0;
  }
  .bar .master input {
    width: 100%;
    min-width: 0;
  }
  .bar button {
    padding: 0 8px;
  }

  /* Sideways phone and Live: a strip along the edge. */
  .right,
  .strip {
    flex-direction: column;
    align-items: stretch;
    padding: var(--gap);
    background: var(--surface);
    overflow-y: auto;
  }
  .right {
    width: 96px;
    border-left: 1px solid var(--line);
  }
  .strip {
    width: 120px;
    border-right: 1px solid var(--line);
  }
  .right .master input,
  .strip .master input {
    width: 100%;
  }
</style>
