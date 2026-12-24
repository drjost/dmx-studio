<script lang="ts">
  // The property panel of one fixture opened from its band in the Channels
  // view: type, address, a link to the patch in Setup, intensity, colour and
  // position set by hand, "Release this fixture" and "Locate" (US-150).
  import Panel from "./screens/Panel.svelte";
  import type { Attribute } from "./protocol/Attribute";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { State } from "./protocol/State";
  import { channelKind, properties, releaseFixtureMessages } from "./lib/channelsview";
  import { propertyMessage } from "./lib/mixing";
  import { locateMessage } from "./lib/phonesetup";
  import { levelOf } from "./lib/show";

  let {
    show,
    id,
    mode,
    send,
    onsetup,
    onclose,
  }: {
    show: State;
    id: number;
    mode: "sheet" | "drawer" | "side";
    send: (message: ClientMessage) => void;
    onsetup: () => void;
    onclose: () => void;
  } = $props();

  const fixture = $derived(show.fixtures.find((f) => f.id === id));
  const info = $derived(properties(show, id));
  const handSet = $derived(releaseFixtureMessages(show, id).length > 0);

  // @req FR-349, FR-535
  function set(attribute: Attribute, event: Event) {
    send(propertyMessage([id], attribute, Number((event.target as HTMLInputElement).value)));
  }
</script>

<Panel title={fixture?.name ?? "Fixture"} {mode} {onclose}>
  {#if info}
    <!-- @req FR-349 -->
    <p class="meta">{info.type} · {info.address}</p>
    <p><button type="button" class="link" onclick={onsetup}>Change the patch in Setup</button></p>
    <div class="list">
      {#each info.attributes as attribute (attribute)}
        <label class="fader">
          <span>{channelKind(attribute).name}</span>
          <input
            type="range"
            min="0"
            max="100"
            step="1"
            value={levelOf(show, [id], attribute)}
            oninput={(e) => set(attribute, e)}
          />
          <output>{Math.round(levelOf(show, [id], attribute))} %</output>
        </label>
      {/each}
    </div>
    <div class="actions">
      <!-- @req FR-214 -->
      <button type="button" onclick={() => send(locateMessage(id))}>Locate</button>
      <!-- @req FR-342 -->
      <button
        type="button"
        disabled={!handSet}
        onclick={() => {
          for (const m of releaseFixtureMessages(show, id)) send(m);
        }}
      >
        Release this fixture
      </button>
    </div>
  {:else}
    <p class="empty">This fixture no longer exists.</p>
  {/if}
</Panel>

<style>
  .meta {
    color: var(--muted);
  }
  .link {
    background: transparent;
    border: 0;
    padding: 0;
    color: var(--accent);
    text-decoration: underline;
  }
  .fader {
    display: flex;
    min-height: var(--row-h);
    flex-direction: row;
    align-items: center;
    gap: var(--pad);
    padding: 0 10px;
    border-top: 1px solid var(--line);
  }
  .fader:first-child {
    border-top: 0;
  }
  .fader span {
    width: 5.5rem;
  }
  .fader input {
    flex: 1;
  }
  .fader output {
    width: 3rem;
    text-align: right;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }
</style>
