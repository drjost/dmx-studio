<script lang="ts">
  import type { State } from "./protocol/State";
  import type { Attribute } from "./protocol/Attribute";
  import { Connection, serverUrl, type Status } from "./lib/connection";
  import Settings from "./Settings.svelte";
  import ChannelView from "./ChannelView.svelte";
  import Scenes from "./Scenes.svelte";
  import Projects from "./Projects.svelte";
  import type { ProjectList } from "./lib/connection";
  import { addFixtureMessage, attributesOf, levelOf, setMessage, toggle } from "./lib/show";

  let show: State | undefined = $state();
  let error = $state("");
  let selection: number[] = $state([]);
  let status: Status = $state("connecting");
  let projects: ProjectList | undefined = $state();

  const connection = new Connection(serverUrl(window.location), {
    state: (s) => (show = s),
    error: (e) => (error = e),
    status: (s) => (status = s),
    projects: (p) => (projects = p),
  });

  let name = $state("");
  let typeName = $state("");
  let universe = $state(1);
  let address = $state(1);

  const fixtureType = $derived(show?.fixture_types.find((t) => t.name === typeName));
  const attributes = $derived(show ? attributesOf(show, selection) : []);

  function add(event: SubmitEvent) {
    event.preventDefault();
    const mode = fixtureType?.modes[0];
    if (!fixtureType || !mode) return;
    error = "";
    connection.send(
      addFixtureMessage(name || fixtureType.name, fixtureType.name, mode.name, universe, address),
    );
    address += mode.channels.length;
    name = "";
  }

  function set(attribute: Attribute, event: Event) {
    const level = Number((event.target as HTMLInputElement).value);
    connection.send(setMessage(selection, attribute, level));
  }
</script>

<header>
  <h1>dmx-studio</h1>
  {#if show}
    <!-- @req FR-136 -->
    <button
      type="button"
      class={["output", { off: !show.output_enabled }]}
      aria-pressed={show.output_enabled}
      onclick={() => connection.send({ type: "SetOutputEnabled", enabled: !show!.output_enabled })}
    >
      DMX output {show.output_enabled ? "on" : "off"}
    </button>
  {/if}
  <span class="status">{status === "connecting" ? "connecting …" : status}</span>
</header>

{#if show && !show.output_enabled}
  <p class="output-off" role="status">
    DMX output is off: nothing is sent to the lights. Values still change.
  </p>
{/if}

{#if status === "outdated"}
  <p class="outdated" role="status">
    Connection to the server lost. The values shown may be outdated; reconnecting …
  </p>
{/if}

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}

{#if show}
  <section>
    <h2>Add fixture</h2>
    <form onsubmit={add}>
      <label>
        Type
        <select bind:value={typeName} required>
          <option value="" disabled>choose …</option>
          {#each show.fixture_types as t (t.name)}
            <option value={t.name}>{t.name}</option>
          {/each}
        </select>
      </label>
      <label>Name <input bind:value={name} placeholder={typeName || "name"} /></label>
      <label>Universe <input type="number" min="1" bind:value={universe} required /></label>
      <label>Address <input type="number" min="1" max="512" bind:value={address} required /></label>
      <button type="submit" disabled={!fixtureType}>Add</button>
    </form>
  </section>

  <section>
    <h2>Fixtures</h2>
    {#if show.fixtures.length === 0}
      <p>No fixtures yet.</p>
    {:else}
      <ul class="fixtures">
        {#each show.fixtures as f (f.id)}
          <li>
            <label class={{ selected: selection.includes(f.id) }}>
              <input
                type="checkbox"
                checked={selection.includes(f.id)}
                onchange={() => (selection = toggle(selection, f.id))}
              />
              <strong>{f.name}</strong>
              <small>{f.type_name} · U{f.universe}.{f.address}</small>
            </label>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  {#if attributes.length > 0}
    <section>
      <h2>Selected fixtures</h2>
      {#each attributes as attribute (attribute)}
        <label class="fader">
          <span>{attribute}</span>
          <input
            type="range"
            min="0"
            max="100"
            step="1"
            value={levelOf(show, selection, attribute)}
            oninput={(e) => set(attribute, e)}
          />
          <output>{Math.round(levelOf(show, selection, attribute))} %</output>
        </label>
      {/each}
    </section>
  {/if}

  <Scenes {show} {selection} send={(m) => connection.send(m)} />
  <Projects {show} {projects} send={(m) => connection.send(m)} />
  <Settings {show} send={(m) => connection.send(m)} />
  <ChannelView {show} send={(m) => connection.send(m)} />
{/if}

<style>
  :global(body) {
    margin: 0;
    font-family: system-ui, sans-serif;
    background: #111;
    color: #eee;
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.5rem;
    padding: 0.5rem 1rem;
    background: #222;
  }
  /* @req NFR-020 */
  .output {
    min-height: 44px;
    font-size: 1rem;
  }
  .output.off,
  .output-off {
    background: #a60;
    color: #fff;
  }
  .output-off {
    margin: 0;
    padding: 0.5rem 1rem;
  }
  h1 {
    font-size: 1.2rem;
    margin: 0;
  }
  section {
    padding: 0.5rem 1rem;
  }
  form {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: end;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }
  /* @req NFR-020 */
  input,
  select,
  button {
    min-height: 44px;
    font-size: 1rem;
  }
  .fixtures {
    list-style: none;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(10rem, 1fr));
    gap: 0.5rem;
  }
  .fixtures label {
    flex-direction: row;
    align-items: center;
    padding: 0.5rem;
    background: #222;
    border-radius: 4px;
    min-height: 44px;
  }
  .fixtures label.selected {
    outline: 2px solid #4af;
  }
  .fader {
    flex-direction: row;
    align-items: center;
    gap: 1rem;
  }
  .fader span {
    width: 6rem;
  }
  .fader input {
    flex: 1;
  }
  .outdated {
    background: #653;
    padding: 0.5rem 1rem;
    margin: 0;
  }
  .error {
    background: #622;
    padding: 0.5rem 1rem;
    margin: 0;
  }
</style>
