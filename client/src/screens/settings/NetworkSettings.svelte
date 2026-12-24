<script lang="ts">
  // The network settings of the server (US-022): web port and the network
  // interface for DMX output, tried for 60 seconds before they are kept.
  import type { ClientMessage } from "../../protocol/ClientMessage";
  import type { NetworkStatus } from "../../protocol/NetworkStatus";
  import {
    announcedAddress,
    hostNameMessage,
    interfaceLabel,
    networkForm,
    networkMessage,
    trialText,
    type NetworkForm,
  } from "../../lib/network";

  let {
    network,
    send,
  }: {
    network: { status: NetworkStatus | undefined; at: number; unreachable: boolean };
    send: (message: ClientMessage) => void;
  } = $props();

  let form: NetworkForm | undefined = $state();
  let hostName = $state("");
  let now = $state(Date.now());

  // The form starts again from the server's settings whenever they change.
  $effect(() => {
    if (network.status) {
      form = networkForm(network.status);
      hostName = network.status.host_name ?? "";
    }
  });

  $effect(() => {
    if (!network.status?.trial) return;
    const timer = setInterval(() => (now = Date.now()), 250);
    return () => clearInterval(timer);
  });

  // @req FR-046
  const countdown = $derived(
    network.status ? trialText(network.status, Math.max(0, now - network.at)) : null,
  );

  // @req FR-050
  function rename(event: SubmitEvent) {
    event.preventDefault();
    send(hostNameMessage(hostName));
  }

  // @req FR-045
  function apply(event: SubmitEvent) {
    event.preventDefault();
    if (form) send(networkMessage(form));
  }
</script>

<section aria-labelledby="network-title">
  <h2 id="network-title">Network</h2>
  {#if network.status === undefined || form === undefined}
    <p class="hint">This server does not offer its network settings.</p>
  {:else}
    {#if countdown}
      <!-- @req FR-046 -->
      <div class="callout" role="status">
        <strong>{countdown}</strong>
        {#if network.unreachable}
          <p>
            This device cannot reach port {network.status.settings.web_port}. Open the new address
            on a device that can, or wait for the old settings.
          </p>
        {/if}
      </div>
    {:else if network.status.reverted}
      <!-- @req FR-046 -->
      <div class="callout" role="status">
        No device connected through the new web port: the previous settings are back.
      </div>
    {/if}
    {#if network.status.host_name !== null}
      <!-- @req FR-050 -->
      <form onsubmit={rename}>
        <label>
          Host name
          <span class="host">
            <input bind:value={hostName} maxlength="63" required autocomplete="off" />
            <span>.local</span>
          </span>
        </label>
        <p class="hint">
          Devices in this network open the user interface at {announcedAddress(network.status)}.
        </p>
        <div class="actions">
          <button type="submit">Rename</button>
        </div>
      </form>
    {/if}
    <form onsubmit={apply}>
      <label>
        Web port
        <input type="number" min="1" max="65535" bind:value={form.webPort} required />
      </label>
      <label>
        Network interface for DMX output
        <select bind:value={form.outputAddress}>
          <option value="">{interfaceLabel(null)}</option>
          {#each network.status.addresses as address (address)}
            <option value={address}>{interfaceLabel(address)}</option>
          {/each}
        </select>
      </label>
      <p class="hint">
        Every connected device opens the new address by itself. If none connects through the new web
        port within 60 seconds, the previous settings return.
      </p>
      <div class="actions">
        <button type="submit" class="primary" disabled={network.status.trial !== null}>
          Apply
        </button>
      </div>
    </form>
  {/if}
</section>

<style>
  form {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap);
  }
  form label {
    flex: 1 1 10rem;
  }
  .hint {
    width: 100%;
  }
  .host {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .host input {
    flex: 1;
  }
</style>
