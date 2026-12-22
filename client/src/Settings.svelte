<script lang="ts">
  import type { State } from "./protocol/State";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import { untrack } from "svelte";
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

  let { show, send }: { show: State; send: (message: ClientMessage) => void } = $props();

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

  // @req FR-139
  function setPassword(event: SubmitEvent) {
    event.preventDefault();
    send({ type: "SetHotspotPassword", password });
    password = "";
  }

  function apply(event: SubmitEvent) {
    event.preventDefault();
    if (!edit) return;
    send(applyUniverse(edit));
    edit = undefined;
  }
</script>

<section>
  <h2>Universes</h2>
  <ul class="universes">
    {#each universesToShow(show.universes) as universe (universe)}
      <li>
        <button type="button" onclick={() => open(universe)}>
          <strong>U{universe}</strong>
          <small>{describeRoute(routeOf(universe))}</small>
        </button>
      </li>
    {/each}
  </ul>
</section>

{#if edit}
  <div class="backdrop" role="presentation" onclick={() => (edit = undefined)}></div>
  <div class="sheet" role="dialog" aria-modal="true" aria-labelledby="sheet-title">
    <h3 id="sheet-title">Universe {edit.universe}</h3>
    {#if edit.theirs !== null}
      <!-- @req FR-068 -->
      <div class="conflict" role="alert">
        <strong>Changed on another device just now</strong>
        <p>Their values: {describeRoute(edit.theirs)}</p>
        <p>Your input below is kept. Apply replaces their values with yours.</p>
        <div class="actions">
          <button type="button" onclick={() => (edit = useTheirs(edit!))}>Use their values</button>
          <button type="button" onclick={() => (edit = keepMine(edit!))}>Keep mine</button>
        </div>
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

<section>
  <h2>Fallback Wi-Fi</h2>
  <p class="hint">
    On a Raspberry Pi without a network 2 minutes after start, the server opens the Wi-Fi
    "dmx-studio". Its password is "dmx-studio" until you change it.
  </p>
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

<style>
  .hint {
    margin: 0;
    opacity: 0.8;
  }
  .universes {
    list-style: none;
    padding: 0;
    margin: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(9rem, 1fr));
    gap: 0.5rem;
  }
  .universes button {
    width: 100%;
    min-height: 64px;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: center;
    gap: 2px;
    text-align: left;
    background: #16181d;
    border: 1px solid #23262d;
    border-radius: 12px;
  }
  .universes small {
    color: #9ba1ab;
  }
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.62);
    z-index: 10;
  }
  .sheet {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    margin: 0 auto;
    max-width: 560px;
    max-height: 85vh;
    overflow-y: auto;
    box-sizing: border-box;
    padding: 16px 16px 24px;
    background: #15171b;
    border: 1px solid #23262d;
    border-bottom: 0;
    border-radius: 16px 16px 0 0;
    z-index: 11;
  }
  .conflict {
    margin: 0.75rem 0;
    padding: 0.75rem;
    border: 1px solid #f5b544;
    border-radius: 12px;
    background: #211a0c;
  }
  .conflict p {
    margin: 0.4rem 0;
  }
  .actions {
    width: 100%;
    display: flex;
    gap: 0.5rem;
    justify-content: flex-end;
    flex-wrap: wrap;
  }
  form {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: end;
    margin-top: 0.5rem;
  }
  h3 {
    width: 100%;
    margin: 0;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }
  input,
  select,
  button {
    min-height: 44px;
    font-size: 1rem;
  }
</style>
