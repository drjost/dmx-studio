<script lang="ts">
  import type { State } from "./protocol/State";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { NodeList } from "./protocol/NodeList";
  import { nodeOutputs, routeToNode, warningText } from "./lib/nodes";
  import { onDestroy, onMount, untrack } from "svelte";
  import type { HotspotPassword } from "./protocol/HotspotPassword";
  import { describeRoute, universesToShow } from "./lib/settings";
  import {
    applyUniverse,
    keepMine,
    onState,
    openUniverse,
    useTheirs,
    type UniverseEdit,
  } from "./lib/conflict";
  import { artNetLabel, oneBasedHint } from "./lib/artnet";

  let {
    show,
    send,
    nodes,
    part,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    nodes?: NodeList;
    /** Only this section, for a page of its own on the phone (FR-1200). */
    part?: "universes" | "wifi";
  } = $props();

  const outputs = $derived(nodeOutputs(nodes));
  let chosenOutput = $state("");

  /** Sends the universe of the sheet to the chosen output of a listed node (FR-089). */
  // @req FR-089
  function sendToNode() {
    const output = outputs[Number(chosenOutput)];
    if (!edit || output === undefined) return;
    send(routeToNode(edit.universe, output.node, output.portAddress));
    edit = undefined;
    chosenOutput = "";
  }

  // The universe sheet (ADR-0040) keeps the input when another device changes the universe.
  let edit: UniverseEdit | undefined = $state();

  function routeOf(universe: number) {
    return show.universes.find((u) => u.universe === universe)?.route ?? null;
  }

  function open(universe: number) {
    edit = openUniverse(universe, routeOf(universe));
  }

  // @req FR-068
  $effect(() => {
    const universes = show.universes;
    untrack(() => {
      if (edit) edit = onState(edit, universes);
    });
  });

  let password = $state("");

  /** The password of this device; `undefined` until the server has answered. */
  let current: string | null | undefined = $state();
  /** Whether this computer can open the hotspot (no NetworkManager in a container). */
  let available = $state(true);
  let reread: ReturnType<typeof setTimeout> | undefined;

  // @req FR-1319, FR-1578
  async function readPassword() {
    try {
      const response = await fetch("/api/hotspot");
      if (response.ok) {
        const answer = (await response.json()) as HotspotPassword;
        current = answer.password;
        available = answer.available;
      }
    } catch {
      current = undefined;
    }
  }

  onMount(() => {
    if (part !== "universes") void readPassword();
  });
  onDestroy(() => clearTimeout(reread));

  // @req FR-1318, FR-1319
  function setPassword(event: SubmitEvent) {
    event.preventDefault();
    send({ type: "SetHotspotPassword", password });
    password = "";
    // The server answers over the socket only if it refuses; ask what it has now.
    reread = setTimeout(() => void readPassword(), 500);
  }

  function apply(event: SubmitEvent) {
    event.preventDefault();
    if (!edit) return;
    send(applyUniverse(edit));
    edit = undefined;
  }
</script>

{#if part !== "wifi"}
  <section>
    <h2>Universes</h2>
    <ul class="list universes">
      {#each universesToShow(show.universes) as universe (universe)}
        <li>
          <button type="button" onclick={() => open(universe)}>
            <strong>U{universe}</strong>
            <span class="meta">
              {describeRoute(routeOf(universe))}
              {#if warningText(nodes, universe)}
                <!-- @req FR-090 -->
                <span class="warning" role="status">⚠ {warningText(nodes, universe)}</span>
              {/if}
            </span>
            <span class="chevron" aria-hidden="true">›</span>
          </button>
        </li>
      {/each}
    </ul>
  </section>
{/if}

{#if edit}
  <div class="backdrop" role="presentation" onclick={() => (edit = undefined)}></div>
  <div class="sheet" role="dialog" aria-modal="true" aria-labelledby="sheet-title">
    <h3 id="sheet-title">Universe {edit.universe}</h3>
    {#if edit.theirs !== null}
      <!-- @req FR-068 -->
      <div class="callout" role="alert">
        <strong>Changed on another device just now</strong>
        <p>Their values: {describeRoute(edit.theirs)}</p>
        <p>Your input below is kept. Apply replaces their values with yours.</p>
        <div class="actions">
          <button type="button" onclick={() => (edit = useTheirs(edit!))}>Use their values</button>
          <button type="button" onclick={() => (edit = keepMine(edit!))}>Keep mine</button>
        </div>
      </div>
    {/if}
    {#if outputs.length > 0}
      <!-- @req FR-089 -->
      <div class="to-node">
        <label>
          Output of a listed node
          <select bind:value={chosenOutput}>
            <option value="">choose an output</option>
            {#each outputs as output, i (`${output.node.address}-${output.portAddress}`)}
              <option value={String(i)}>{output.label}</option>
            {/each}
          </select>
        </label>
        <button type="button" disabled={chosenOutput === ""} onclick={sendToNode}>
          Send to this output
        </button>
      </div>
    {/if}
    <form onsubmit={apply}>
      <label>
        Protocol
        <select bind:value={edit.form.protocol}>
          <option value="none">not sent</option>
          <option value="ArtNet">Art-Net</option>
          <option value="Sacn">sACN</option>
        </select>
      </label>
      {#if edit.form.protocol === "ArtNet"}
        <label>
          Target address
          <input
            bind:value={edit.form.target}
            placeholder="auto, 192.168.1.50, or several separated by commas"
            required
          />
        </label>
        <label>
          Art-Net universe
          <input type="number" min="0" max="32767" bind:value={edit.form.portAddress} required />
        </label>
        <!-- @req FR-134 -->
        <p class="hint">
          {artNetLabel(edit.form.portAddress)} (net:sub-net:universe); {oneBasedHint(
            edit.form.portAddress,
          )}
        </p>
      {:else if edit.form.protocol === "Sacn"}
        <label>
          sACN universe
          <input type="number" min="1" max="63999" bind:value={edit.form.sacnUniverse} required />
        </label>
        <label>
          Priority
          <input type="number" min="0" max="200" bind:value={edit.form.priority} required />
        </label>
        <label>
          Target address
          <input bind:value={edit.form.target} placeholder="empty: multicast" />
        </label>
      {/if}
      <div class="actions">
        <button type="button" onclick={() => (edit = undefined)}>Cancel</button>
        <button type="submit" class="primary">Apply</button>
      </div>
    </form>
  </div>
{/if}

{#if part !== "universes"}
  <section>
    <h2>Fallback Wi-Fi</h2>
    <!-- @req FR-1578 -->
    <p class="hint">
      {#if available}
        On a Raspberry Pi without a network 2 minutes after start, the server opens the Wi-Fi
        "dmx-studio". Each device has a password of its own.
      {:else}
        The fallback Wi-Fi is not available on this computer.
      {/if}
    </p>
    {#if current}
      <!-- @req FR-1319 -->
      <p>Password: <code>{current}</code></p>
    {:else if current === null}
      <p class="hint">
        This server has no hotspot password yet: it makes one on a device with Wi-Fi.
      </p>
    {/if}
    <form onsubmit={setPassword}>
      <label>
        New password
        <input
          type="password"
          bind:value={password}
          minlength="8"
          maxlength="63"
          autocomplete="new-password"
          required
        />
      </label>
      <button type="submit">Set password</button>
    </form>
  </section>
{/if}

<style>
  /* Shared tokens and base styles: app.css (ADR-0042). */
  .universes li {
    padding: 0;
  }
  .universes button {
    flex: 1;
    min-height: var(--row-h);
    justify-content: flex-start;
    gap: var(--pad);
    padding: 0 10px;
    background: transparent;
    border: 0;
    border-radius: 0;
    text-align: left;
  }
  .universes button:hover {
    background: var(--surface-2);
  }
  .universes strong {
    width: 2.5rem;
  }
  .universes .meta {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--muted);
    font-size: var(--fs-small);
  }
  .warning {
    display: block;
    color: var(--accent);
    white-space: normal;
  }
  .to-node {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--gap);
    width: 100%;
  }
  .to-node label {
    flex: 1 1 12rem;
  }
  .chevron {
    color: var(--muted);
    font-size: 16px;
  }
  .actions {
    width: 100%;
  }
  form {
    margin-top: var(--gap);
  }
  .sheet form label {
    flex: 1 1 10rem;
  }
  h3 {
    width: 100%;
    margin: 0;
    font-size: var(--fs);
    color: var(--text);
    text-transform: none;
    letter-spacing: normal;
  }
  .hint {
    width: 100%;
  }
</style>
