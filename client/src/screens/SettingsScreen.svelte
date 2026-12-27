<script lang="ts">
  // Settings: output, network, universes and nodes, from the show-name menu,
  // the output state in the top bar or More (FR-526), without a view bar
  // (@req FR-1102).
  import { buttonsSaveMessage } from "../lib/scenes";
  import MasterDevice from "../MasterDevice.svelte";
  import MidiLinks from "../MidiLinks.svelte";
  import Settings from "../Settings.svelte";
  import type { ScreenContext } from "./context";
  import MixDefaults from "./settings/MixDefaults.svelte";
  import NetworkSettings from "./settings/NetworkSettings.svelte";
  import NodeList from "./settings/NodeList.svelte";

  let { ctx }: { ctx: ScreenContext } = $props();
  let output: HTMLElement | undefined = $state();
  let network: HTMLElement | undefined = $state();
  let mix: HTMLElement | undefined = $state();

  // @req FR-526
  $effect(() => {
    if (ctx.section === "Output") output?.scrollIntoView?.({ block: "start" });
    if (ctx.section === "Network") network?.scrollIntoView?.({ block: "start" });
    // @req FR-1017
    if (ctx.section === "Mix") mix?.scrollIntoView?.({ block: "start" });
  });
</script>

<section bind:this={output} id="output">
  <div class="heading">
    <h2>Output</h2>
    <!-- @req FR-136 -->
    <button
      type="button"
      class={["switch", { off: !ctx.show.output_enabled }]}
      aria-pressed={ctx.show.output_enabled}
      onclick={() => ctx.send({ type: "SetOutputEnabled", enabled: !ctx.show.output_enabled })}
    >
      DMX output {ctx.show.output_enabled ? "on" : "off"}
    </button>
  </div>
</section>
<!-- @req FR-073, FR-074, FR-078, FR-081 -->
<MasterDevice
  show={ctx.show}
  send={ctx.send}
  status={ctx.master.status}
  previous={ctx.master.previous}
/>
<Settings show={ctx.show} send={ctx.send} nodes={ctx.nodes} />
<!-- @req FR-1037 -->
<div bind:this={mix} id="mix">
  <MixDefaults show={ctx.show} send={ctx.send} />
</div>
<!-- @req FR-1065 -->
<section>
  <h2>Scenes</h2>
  <label class="check">
    <input
      type="checkbox"
      checked={ctx.show.buttons_save ?? false}
      onchange={(e) => ctx.send(buttonsSaveMessage((e.target as HTMLInputElement).checked))}
    />
    Buttons may save scenes: a button with "Save current scene" saves after a hold of 1 s
  </label>
</section>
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

<style>
  .check {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: var(--pad);
  }
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--pad);
  }
  .heading h2 {
    margin: 0;
  }
  .switch {
    font-weight: 600;
    background: var(--ok-bg);
    border-color: var(--ok-line);
    color: var(--ok);
  }
  .switch.off {
    background: var(--line-strong);
    border-color: var(--muted);
    color: #fff;
  }
</style>
