<script lang="ts">
  // Settings > About: the version, the licence and the licences of the
  // third-party code and fonts, as built into the server (US-709, ADR-0139).
  import { onMount } from "svelte";
  import type { About } from "../../protocol/About";

  let about: About | undefined = $state();
  let failed = $state(false);

  // @req FR-1309
  onMount(async () => {
    try {
      const response = await fetch("/api/about");
      if (!response.ok) throw new Error(response.statusText);
      about = (await response.json()) as About;
    } catch {
      failed = true;
    }
  });
</script>

<section>
  <h2>About</h2>
  <p>
    {about ? `dmx-studio ${about.version}` : "dmx-studio"}<br />
    MIT, copyright drjost
  </p>
  {#if about}
    <details>
      <summary>Third-party notices</summary>
      <pre>{about.notices}</pre>
    </details>
  {:else if failed}
    <p class="hint">The third-party notices could not be loaded.</p>
  {/if}
</section>

<style>
  details,
  pre {
    width: 100%;
    min-width: 0;
  }
  summary {
    min-height: var(--row-h);
    cursor: pointer;
  }
  pre {
    overflow: auto;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: var(--fs-small);
    color: var(--muted);
  }
</style>
