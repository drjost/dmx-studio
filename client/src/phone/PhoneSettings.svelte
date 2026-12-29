<script lang="ts">
  // Settings on the phone (US-680, ADR-0135): a list of the sections with
  // their state, and each section as a page of its own. The sections are those
  // of the wide layout; the way back is in the header (FR-1208).
  import MasterDevice from "../MasterDevice.svelte";
  import MidiLinks from "../MidiLinks.svelte";
  import Settings from "../Settings.svelte";
  import About from "../screens/settings/About.svelte";
  import { SETTINGS_SECTIONS, settingsSection, settingsState } from "../lib/phonesettings";
  import type { ScreenContext } from "../screens/context";
  import MixDefaults from "../screens/settings/MixDefaults.svelte";
  import NetworkSettings from "../screens/settings/NetworkSettings.svelte";
  import NodeList from "../screens/settings/NodeList.svelte";
  import OutputSettings from "../screens/settings/OutputSettings.svelte";
  import SceneSettings from "../screens/settings/SceneSettings.svelte";
  import Traffic from "../screens/settings/Traffic.svelte";

  let { ctx }: { ctx: ScreenContext } = $props();

  // @req FR-1203
  const section = $derived(settingsSection(ctx.section));
</script>

<!-- @req FR-1200, FR-1201, FR-1202 -->
{#key section}
  <div class="phonepage">
    {#if section === undefined}
      <div class="sections" role="group" aria-label="Settings">
        {#each SETTINGS_SECTIONS as s (s.id)}
          <button type="button" class="phonerow" onclick={() => ctx.open("Settings", s.id)}>
            <span class="words">
              <span class="name">{s.name}</span>
              <span class="sub">{settingsState(s.id, ctx)}</span>
            </span>
            <span class="chev" aria-hidden="true">›</span>
          </button>
        {/each}
      </div>
    {:else if section === "Output"}
      <OutputSettings show={ctx.show} send={ctx.send} />
    {:else if section === "Master"}
      <MasterDevice
        show={ctx.show}
        send={ctx.send}
        status={ctx.master.status}
        previous={ctx.master.previous}
      />
    {:else if section === "Universes"}
      <!-- @req FR-1204 -->
      <Settings show={ctx.show} send={ctx.send} nodes={ctx.nodes} part="universes" />
    {:else if section === "Wifi"}
      <Settings show={ctx.show} send={ctx.send} nodes={ctx.nodes} part="wifi" />
    {:else if section === "Mix"}
      <MixDefaults show={ctx.show} send={ctx.send} />
    {:else if section === "Scenes"}
      <SceneSettings show={ctx.show} send={ctx.send} />
    {:else if section === "Nodes"}
      <NodeList nodes={ctx.nodes} send={ctx.send} />
    {:else if section === "Network"}
      <NetworkSettings network={ctx.network} send={ctx.send} />
    {:else if section === "Performance"}
      <!-- @req FR-1507 -->
      <Traffic connected={ctx.connected} send={ctx.send} devices={ctx.traffic} />
    {:else if section === "About"}
      <!-- @req FR-1309 -->
      <About />
    {:else if ctx.midi}
      <MidiLinks
        show={ctx.show}
        send={ctx.send}
        router={ctx.midi.router}
        version={ctx.midi.version}
      />
    {/if}
  </div>
{/key}
