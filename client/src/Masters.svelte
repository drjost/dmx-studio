<script lang="ts">
  // The masters (ADR-0063): grand master, Blackout and Freeze in the top bar
  // of the wide layout (FR-553); with Stop all and Tap in the masters bar of
  // the phone (FR-503) and its strip on the right of a sideways phone
  // (FR-552); with the speed master in the fixed strip of Live.
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { State } from "./protocol/State";
  import { createTapTempo } from "./lib/animations";
  import { sessionActive, stopAllMessage } from "./lib/session";
  import {
    blackoutMessage,
    freezeMessage,
    grandMasterMessage,
    stopAllMessages,
    tapMessages,
  } from "./lib/shell";

  let {
    show,
    send,
    place,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    place: "top" | "bar" | "right" | "strip";
  } = $props();

  const tempo = createTapTempo();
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

  // @req FR-503
  function tap() {
    const seconds = tempo.tap(performance.now());
    if (seconds !== null) for (const message of tapMessages(show, seconds)) send(message);
  }

  // @req FR-106
  function setSpeed(event: Event) {
    send({ type: "SetSpeedMaster", level: Number((event.target as HTMLInputElement).value) });
  }
</script>

<!-- @req FR-026, FR-028, FR-202, FR-203, FR-503, FR-552, FR-553 -->
<div class={["masters", place]} role="group" aria-label="Masters">
  <label class={["master", { lowered: show.grand_master < 100 }]}>
    <span>GM {Math.round(show.grand_master)} %</span>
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
    class={["blackout", { on: show.blackout }]}
    aria-pressed={show.blackout}
    onclick={() => send(blackoutMessage(show))}
  >
    Blackout
  </button>
  <button
    type="button"
    class={["freeze", { on: show.frozen }]}
    aria-pressed={show.frozen}
    onclick={() => send(freezeMessage(show))}
  >
    Freeze
  </button>
  {#if full}
    <button type="button" class="plain" disabled={running === 0} onclick={stopAll}>
      Stop all
    </button>
    <button type="button" class="plain" onclick={tap} title="Tap the tempo of running animations">
      Tap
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
    font-weight: 600;
  }
  /* Blackout and Freeze carry the amber accent (ADR-0042). */
  .blackout,
  .freeze {
    border-color: var(--accent);
    color: var(--accent);
    background: transparent;
  }
  .blackout.on,
  .freeze.on {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .master {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 2px;
    font-size: var(--fs-label);
    font-weight: 600;
    color: var(--label);
  }
  .master input {
    width: 88px;
  }
  .master.lowered {
    color: var(--accent);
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
