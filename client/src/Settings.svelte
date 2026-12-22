<script lang="ts">
  import type { State } from "./protocol/State";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import {
    assignMessage,
    describeRoute,
    formFor,
    universesToShow,
    type RouteForm,
  } from "./lib/settings";
  import { artNetLabel, oneBasedHint } from "./lib/artnet";

  let { show, send }: { show: State; send: (message: ClientMessage) => void } = $props();

  let editing: number | undefined = $state();
  let form: RouteForm = $state(formFor(1, null));

  function routeOf(universe: number) {
    return show.universes.find((u) => u.universe === universe)?.route ?? null;
  }

  function edit(universe: number) {
    editing = universe;
    form = formFor(universe, routeOf(universe));
  }

  let password = $state("");

  // @req FR-139
  function setPassword(event: SubmitEvent) {
    event.preventDefault();
    send({ type: "SetHotspotPassword", password });
    password = "";
  }

  function apply(event: SubmitEvent) {
    event.preventDefault();
    if (editing === undefined) return;
    send(assignMessage(editing, form));
    editing = undefined;
  }
</script>

<section>
  <h2>Output</h2>
  <ul class="universes">
    {#each universesToShow(show.universes) as universe (universe)}
      <li>
        <span>Universe {universe}: {describeRoute(routeOf(universe))}</span>
        <button type="button" onclick={() => edit(universe)}>Change</button>
      </li>
    {/each}
  </ul>

  {#if editing !== undefined}
    <form onsubmit={apply}>
      <h3>Universe {editing}</h3>
      <label>
        Protocol
        <select bind:value={form.protocol}>
          <option value="none">not sent</option>
          <option value="ArtNet">Art-Net</option>
          <option value="Sacn">sACN</option>
        </select>
      </label>
      {#if form.protocol === "ArtNet"}
        <label>
          Target address
          <input
            bind:value={form.target}
            placeholder="auto, 192.168.1.50, or several separated by commas"
            required
          />
        </label>
        <label>
          Art-Net universe
          <input type="number" min="0" max="32767" bind:value={form.portAddress} required />
        </label>
        <!-- @req FR-134 -->
        <p class="hint">
          {artNetLabel(form.portAddress)} (net:sub-net:universe); {oneBasedHint(form.portAddress)}
        </p>
      {:else if form.protocol === "Sacn"}
        <label>
          sACN universe
          <input type="number" min="1" max="63999" bind:value={form.sacnUniverse} required />
        </label>
        <label>
          Priority
          <input type="number" min="0" max="200" bind:value={form.priority} required />
        </label>
        <label>
          Target address
          <input bind:value={form.target} placeholder="empty: multicast" />
        </label>
      {/if}
      <button type="submit">Apply</button>
      <button type="button" onclick={() => (editing = undefined)}>Cancel</button>
    </form>
  {/if}
</section>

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
    display: grid;
    gap: 0.5rem;
  }
  .universes li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 1rem;
    padding: 0.25rem 0.5rem;
    background: #222;
    border-radius: 4px;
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
