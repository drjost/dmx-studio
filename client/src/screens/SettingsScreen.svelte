<script lang="ts">
  // Settings: output, network, universes and nodes, from the show-name menu,
  // the output state in the top bar or More (FR-526), without a view bar
  // (@req FR-1102).
  import MasterDevice from "../MasterDevice.svelte";
  import MidiLinks from "../MidiLinks.svelte";
  import Settings from "../Settings.svelte";
  import type { ScreenContext } from "./context";
  import About from "./settings/About.svelte";
  import MixDefaults from "./settings/MixDefaults.svelte";
  import NetworkSettings from "./settings/NetworkSettings.svelte";
  import NodeList from "./settings/NodeList.svelte";
  import OutputSettings from "./settings/OutputSettings.svelte";
  import SceneSettings from "./settings/SceneSettings.svelte";
  import Traffic from "./settings/Traffic.svelte";

  let { ctx }: { ctx: ScreenContext } = $props();
  let output: HTMLElement | undefined = $state();
  let network: HTMLElement | undefined = $state();
  let mix: HTMLElement | undefined = $state();
  let masterBox: HTMLElement | undefined = $state();
  let universes: HTMLElement | undefined = $state();

  // @req FR-526
  $effect(() => {
    if (ctx.section === "Output") output?.scrollIntoView?.({ block: "start" });
    if (ctx.section === "Network") network?.scrollIntoView?.({ block: "start" });
    // @req FR-1017
    if (ctx.section === "Mix") mix?.scrollIntoView?.({ block: "start" });
    // @req FR-1416
    if (ctx.section === "Master") masterBox?.scrollIntoView?.({ block: "start" });
    // @req FR-1481
    if (ctx.section === "Universes") universes?.scrollIntoView?.({ block: "start" });
  });
</script>

<section bind:this={output} id="output">
  <OutputSettings show={ctx.show} send={ctx.send} />
</section>
<!-- @req FR-073, FR-074, FR-078, FR-081 -->
<div bind:this={masterBox} id="master">
  <MasterDevice
    show={ctx.show}
    send={ctx.send}
    status={ctx.master.status}
    previous={ctx.master.previous}
  />
</div>
<div bind:this={universes} id="universes">
  <Settings show={ctx.show} send={ctx.send} nodes={ctx.nodes} />
</div>
<!-- @req FR-1037 -->
<div bind:this={mix} id="mix">
  <MixDefaults show={ctx.show} send={ctx.send} />
</div>
<SceneSettings show={ctx.show} send={ctx.send} />
<!-- @req FR-085, FR-086, FR-087, FR-088 -->
<NodeList nodes={ctx.nodes} send={ctx.send} />
<div bind:this={network} id="network">
  <!-- @req FR-045, FR-046, FR-049 -->
  <NetworkSettings network={ctx.network} send={ctx.send} />
</div>
<!-- @req FR-031, FR-033 -->
{#if ctx.midi}
  <MidiLinks show={ctx.show} send={ctx.send} router={ctx.midi.router} version={ctx.midi.version} />
{/if}
<!-- @req FR-1507 -->
<Traffic connected={ctx.connected} send={ctx.send} devices={ctx.traffic} />
<!-- @req FR-1309 -->
<About />
