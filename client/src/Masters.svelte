<script lang="ts">
  // @req FR-1635: the phone keeps its controls at the bottom in both
  // orientations. Stop and Tap are in the menu. Desktop uses the top bar
  // or the Live strip with the speed master.
  // Tap sets the one show tempo (FR-381).
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { State } from "./protocol/State";
  import { fullOnDouble } from "./lib/doubletap";
  import { blackoutMessage, freezeMessage, grandMasterMessage, stopAllMessages } from "./lib/shell";
  import { createShowTap, tapTempoMessage, tempoText } from "./lib/tempo";
  import { sessionActive, stopAllMessage } from "./lib/session";
  import SceneBlock from "./components/SceneBlock.svelte";
  import { createHold } from "./lib/hold.svelte";

  import type { PhoneBar } from "./lib/phoneBar.svelte";
  let {
    bar,
    show,
    send,
    place,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    bar?: PhoneBar;
    place: "menu" | "top" | "bar" | "right" | "strip";
  } = $props();

  const taps = createShowTap();
  // @req FR-1506
  const hold = createHold();
  const grandMaster = $derived(hold.show("grand", show.grand_master));
  const speed = $derived(hold.show("speed", show.speed_master ?? 100));
  const full = $derived(place !== "top");
  const running = $derived((show.running_effects?.length ?? 0) + (sessionActive(show) ? 1 : 0));

  // @req FR-202
  function setGrandMaster(event: Event) {
    const level = Number((event.target as HTMLInputElement).value);
    hold.move("grand", level, () => show.grand_master);
    send(grandMasterMessage(level));
  }

  // @req FR-503, FR-991, FR-451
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
    const level = Number((event.target as HTMLInputElement).value);
    hold.move("speed", level, () => show.speed_master ?? 100);
    send({ type: "SetSpeedMaster", level });
  }
</script>

<!-- @req FR-026, FR-028, FR-202, FR-203, FR-503, FR-552, FR-553, FR-1621 -->
{#if place === "strip"}
  <!-- The fixed strip of Live and Session as on the board: a tall grand master, big Blackout and
       Freeze, Stop all with its count, and at the bottom Tap and Speed (ADR-0090). -->
  <div class="masters strip" role="group" aria-label="Masters">
    <div class={["gmbox", { lowered: grandMaster < 100 }]}>
      <span class="cap">Grand master</span>
      <input
        class="vf fader-vertical"
        type="range"
        min="0"
        max="100"
        step="1"
        value={grandMaster}
        aria-label="Grand master"
        {@attach fullOnDouble()}
        oninput={setGrandMaster}
      />
      <span class="mono gmvalue">{Math.round(grandMaster)}%</span>
    </div>
    <!-- @req FR-1128 -->
    <SceneBlock {show} {send} editable />
    <button
      type="button"
      class={["big blackout", { on: show.blackout }]}
      aria-pressed={show.blackout}
      onclick={() => send(blackoutMessage(show))}
    >
      Blackout
    </button>
    <button
      type="button"
      class={["big freeze", { on: show.frozen }]}
      aria-pressed={show.frozen}
      onclick={() => send(freezeMessage(show))}
    >
      Freeze
    </button>
    <button type="button" class="big plain stopall" disabled={running === 0} onclick={stopAll}>
      Stop all
      <small class={{ some: running > 0 }}>
        {running > 0 ? `${running} running` : "none running"}
      </small>
    </button>
    <div class="spacer"></div>
    <button
      type="button"
      class="big plain tapbox"
      onclick={tap}
      title="Tap the show tempo"
      aria-label={`Tap the show tempo, now ${tempoText(show.show_tempo)}`}
    >
      <span class="cap">Tap</span>
      <span class="mono bpm">{Math.round(show.show_tempo ?? 120)}</span>
      <span class="unit">BPM</span>
    </button>
    <label class="speed">
      Speed
      <span class="mono">{Math.round(speed)}%</span>
      <input
        type="range"
        min="0"
        max="200"
        step="1"
        value={speed}
        aria-label="Speed master"
        {@attach fullOnDouble(() => 100)}
        oninput={setSpeed}
      />
    </label>
  </div>
{:else}
  <div class={["masters", place]} role="group" aria-label="Masters">
    <!-- @req FR-1635 -->
    {#if place === "bar" && bar?.visible.includes(false)}
      <button
        type="button"
        class="plain"
        aria-label="Show all controls"
        onclick={() => bar?.restore()}
      >
        ⌃
      </button>
    {/if}
    {#if place !== "menu" && (bar?.visible[0] ?? true)}
      <label class={["master", { lowered: grandMaster < 100 }]}>
        <span class="gm">
          <!-- @req FR-1470: GM only in the phone masters bar. -->
          {#if place === "bar"}
            <span title="Grand master">
              <span aria-hidden="true">GM</span><span class="visually-hidden">Grand master</span>
            </span>
          {:else}
            <span>Grand master</span>
          {/if}
          <span class="mono value">{Math.round(grandMaster)}%</span>
        </span>
        <input
          type="range"
          min="0"
          max="100"
          step="1"
          value={grandMaster}
          aria-label="Grand master"
          {@attach fullOnDouble()}
          oninput={setGrandMaster}
        />
      </label>{/if}
    {#if place === "right"}
      <!-- @req FR-1139 -->
      <SceneBlock {show} {send} editable={false} />
    {/if}
    {#if place === "bar"}
      {#if bar?.visible[1] ?? true}<!-- The bar of the board Phone: Blackout first, short labels (FR-503). -->
        <button
          type="button"
          class={["blackout", { on: show.blackout }]}
          aria-pressed={show.blackout}
          aria-label="Blackout"
          onclick={() => send(blackoutMessage(show))}
        >
          BLACK<br />OUT
        </button>
      {/if}{#if bar?.visible[2] ?? true}<button
          type="button"
          class={["freeze", { on: show.frozen }]}
          aria-pressed={show.frozen}
          aria-label="Freeze"
          onclick={() => send(freezeMessage(show))}
        >
          FRZ
        </button>
      {/if}{:else if place === "menu"}<button
        type="button"
        class="plain stop"
        aria-label="Stop all effects"
        onclick={stopAll}
      >
        STOP
      </button>
      <button
        type="button"
        class="plain tap"
        onclick={tap}
        title="Tap the show tempo"
        aria-label={`Tap the show tempo, now ${tempoText(show.show_tempo)}`}
      >
        <span class="taplabel">TAP</span>
        <span class="mono bpm">{Math.round(show.show_tempo ?? 120)}</span>
      </button>
    {:else}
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
          {#if place === "right"}<small>{tempoText(show.show_tempo)}</small>{/if}
        </button>
      {/if}
    {/if}
  </div>
{/if}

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
    color: var(--blackout);
    background: var(--danger-bg);
    font-weight: 700;
  }
  .freeze.on {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-ink);
  }
  .blackout.on {
    background: var(--blackout-on);
    border-color: var(--blackout);
    color: var(--white);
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
    color: var(--text);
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
    --fader-knob-across: 24px;
  }
  .masters.top .master.lowered input {
    accent-color: var(--warn);
    --fader-fill: var(--warn);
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
  /* Attention is a filled mark, never amber text (ADR-0160). */
  .master.lowered .value,
  .gmbox.lowered .gmvalue {
    padding: 0 4px;
    border-radius: 4px;
    background: var(--warn);
    color: var(--warn-ink);
  }
  .masters.top .master.lowered {
    border-color: var(--warn);
  }

  /* Phone: a bar above the tabs (board Phone): 48 px buttons, short labels. */
  .bar {
    flex-wrap: wrap;
    min-width: 0;
    gap: 6px;
    padding: 4px 8px;
    background: var(--surface);
    border-top: 1px solid var(--line);
  }
  .bar .master {
    flex: 1 1 0;
    min-width: 0;
    gap: 0;
    font-size: var(--fs-small);
    font-weight: 700;
    letter-spacing: 0.04em;
  }
  .bar .master .value {
    font-size: var(--fs-label);
  }
  .bar .master input {
    width: 100%;
    min-width: 0;
    height: 26px;
    --fader-knob-across: 26px;
    margin: 0;
  }
  /* @req FR-1482: amber only while the grand master is below 100%. */
  .bar .master.lowered input {
    accent-color: var(--warn);
    --fader-fill: var(--warn);
  }
  .bar button {
    flex: none;
    height: 48px;
    padding: 0;
    border-radius: 10px;
    font-size: var(--fs-small);
    font-weight: 800;
    line-height: 1.15;
    white-space: normal;
  }
  .bar .blackout {
    width: 58px;
    border-width: 2px;
    border-color: var(--blackout-on);
  }
  .bar .freeze {
    width: 50px;
    border-width: 2px;
    border-color: var(--accent-line);
    background: var(--surface-2);
    color: var(--accent-text);
  }
  .bar .freeze.on {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .menu .stop {
    flex: 1;
    border-color: var(--line-strong);
  }
  .menu .tap {
    flex: 1;
    border-color: var(--line-strong);
    gap: 0;
  }
  .menu .taplabel {
    font-size: var(--fs-small);
    font-weight: 700;
    color: var(--muted);
  }
  .menu .bpm {
    font-size: 14px;
    font-weight: 700;
    color: var(--text);
  }

  /* Sideways phone and Live: a strip along the edge. */
  .right {
    flex-direction: column;
    align-items: stretch;
    padding: var(--gap);
    /* Tight, so that Tap fits a screen 390 px high (FR-503). */
    padding-block: 6px;
    gap: 4px;
    background: var(--surface);
    overflow-y: auto;
  }
  .right {
    width: 96px;
    border-left: 1px solid var(--line);
  }
  .right > :global(.sceneblock) {
    width: 100%;
  }
  .right > :global(.sceneblock > .status) {
    white-space: normal;
  }
  .right .master input {
    width: 100%;
  }
  /* @req FR-503, FR-1470: one line keeps Tap inside a 390 px sideways phone. */
  .right .master .gm {
    display: flex;
    flex-direction: row;
    gap: 2px;
    font-size: 10px;
    line-height: 16px;
    white-space: nowrap;
  }

  /* The strip of Live and Session, from the board: 136 px wide, big targets. */
  .strip {
    flex-direction: column;
    align-items: stretch;
    gap: 10px;
    width: 136px;
    box-sizing: border-box;
    padding: 12px 10px;
    background: var(--surface);
    border-right: 1px solid var(--line);
    overflow-y: auto;
  }
  .strip .cap {
    font-size: var(--fs-label);
    font-weight: 700;
    color: var(--muted);
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .gmbox {
    flex: 1 1 auto;
    min-height: 180px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 8px 0;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--surface-2);
  }
  .gmbox .vf {
    flex: 1 1 0;
    min-height: 100px;
    width: 34px;
    height: auto;
    margin: 0;
    writing-mode: vertical-lr;
    direction: rtl;
    cursor: ns-resize;
    accent-color: var(--text);
    --fader-fill: var(--text);
  }
  .gmvalue {
    font-size: 18px;
    font-weight: 700;
    color: var(--text);
  }
  .gmbox.lowered .vf {
    accent-color: var(--warn);
    --fader-fill: var(--warn);
  }
  .strip .big {
    box-sizing: border-box;
    width: 100%;
    border-radius: 10px;
    border-width: 2px;
    padding: 0 4px;
    font-weight: 800;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .strip .blackout {
    min-height: 64px;
    font-size: 15px;
  }
  .strip .freeze {
    min-height: 56px;
    font-size: 14px;
    font-weight: 700;
    letter-spacing: 0;
  }
  .strip .stopall {
    min-height: 64px;
    flex-direction: column;
    gap: 2px;
    border-width: 1px;
    font-size: var(--fs-button);
    font-weight: 700;
    letter-spacing: 0;
    text-transform: none;
  }
  .stopall small {
    font-size: var(--fs-small);
    font-weight: 500;
    color: var(--muted);
  }
  .stopall small.some {
    color: var(--accent-text);
  }
  .spacer {
    flex: 0 0 0;
  }
  .strip .tapbox {
    min-height: 72px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    border-width: 1px;
    letter-spacing: 0;
    text-transform: none;
  }
  .tapbox .bpm {
    font-size: 20px;
    font-weight: 700;
    color: var(--text);
  }
  .tapbox .unit {
    font-size: var(--fs-small);
    font-weight: 400;
    color: var(--muted);
  }
  .speed {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--fs-label);
    font-weight: 600;
    color: var(--muted);
  }
  .speed .mono {
    color: var(--text);
  }
  .speed input {
    width: 100%;
    height: 28px;
    accent-color: var(--accent-text);
    --fader-fill: var(--accent-text);
  }
</style>
