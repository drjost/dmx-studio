<script lang="ts">
  // MIDI controllers (US-013, US-092; ADR-0078): switch MIDI on for this
  // device, assign a button or fader to a function and see the links of the
  // show. The router itself runs in the shell, so MIDI acts on every screen.
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { State } from "./protocol/State";
  import {
    MIDI_KEY,
    functionName,
    inputName,
    midiFunctions,
    openMidi,
    type MidiRouter,
  } from "./lib/midi";

  let {
    show,
    send,
    router,
    version,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    router: MidiRouter;
    /** Changes whenever the router has news; read so that the view follows it. */
    version: number;
  } = $props();

  let error = $state("");
  let chosen = $state("");

  const functions = $derived(midiFunctions(show));
  const groups = $derived([...new Set(functions.map((f) => f.group))]);
  const links = $derived(show.midi_links ?? []);
  // Read `version` so that devices, the last input and assigning follow the router.
  const devices = $derived((void version, router.devices()));
  const last = $derived((void version, router.last));
  const assigning = $derived((void version, router.assigning));
  const enabled = $derived((void version, router.attached));

  // @req FR-031, FR-033
  async function enable() {
    const problem = await openMidi(
      navigator as Navigator & { requestMIDIAccess?: () => Promise<unknown> },
      router,
    );
    error = problem ?? "";
    if (problem) return;
    try {
      window.localStorage.setItem(MIDI_KEY, "on");
    } catch {
      // Without storage MIDI is asked for again after a reload.
    }
  }

  // @req FR-031
  function assign() {
    const fn = functions[Number(chosen)];
    if (fn) router.assign(fn.link);
  }
</script>

<section aria-labelledby="midi-title">
  <div class="heading">
    <h2 id="midi-title">MIDI</h2>
    {#if !enabled}
      <button type="button" onclick={enable}>Use MIDI on this device</button>
    {/if}
  </div>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  {#if enabled}
    <p class="hint">
      {devices.length === 0
        ? "No controller connected. Plug one in; it is found without a restart."
        : `Connected: ${devices.join(", ")}`}
      {#if last}· Last moved: {inputName(last)}{/if}
    </p>
    <!-- @req FR-031 -->
    <form
      onsubmit={(e) => {
        e.preventDefault();
        assign();
      }}
    >
      <label>
        Function
        <select bind:value={chosen} required disabled={assigning !== null}>
          <option value="" disabled>Choose…</option>
          {#each groups as group (group)}
            <optgroup label={group}>
              {#each functions as fn, i (i)}
                {#if fn.group === group}
                  <option value={String(i)}>{fn.label}</option>
                {/if}
              {/each}
            </optgroup>
          {/each}
        </select>
      </label>
      {#if assigning}
        <span class="waiting" role="status">
          Move a fader, knob or button on the MIDI controller…
        </span>
        <button type="button" onclick={() => router.assign(null)}>Cancel</button>
      {:else}
        <button type="submit" class="primary" disabled={chosen === ""}>Assign</button>
      {/if}
    </form>
  {:else}
    <p class="hint">
      Plug the controller into this device and open dmx-studio in Chrome, Edge or Firefox; on the
      server computer use localhost.
    </p>
  {/if}
  {#if links.length > 0}
    <ul class="links" aria-label="MIDI links">
      {#each links as link (inputName(link.input))}
        <li>
          <span class="input">{inputName(link.input)}</span>
          <span class="fn">{functionName(link.link, show)}</span>
          <button
            type="button"
            aria-label={`Remove the link of ${inputName(link.input)}`}
            onclick={() => send({ type: "RemoveMidiLink", input: link.input })}
          >
            Remove
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  /* Shared tokens and base styles: app.css (ADR-0042). */
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--pad);
  }
  .heading h2 {
    margin: 0;
  }
  form {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--pad);
    margin-top: var(--gap);
  }
  .waiting {
    align-self: center;
    font-weight: 600;
  }
  .links {
    list-style: none;
    margin: var(--gap) 0 0;
    padding: 0;
  }
  .links li {
    display: flex;
    align-items: center;
    gap: var(--pad);
    min-height: var(--cell-h, 44px);
    border-top: 1px solid var(--line);
  }
  .input {
    flex: 1;
    font-variant-numeric: tabular-nums;
  }
  .fn {
    flex: 1;
    color: var(--muted);
  }
</style>
