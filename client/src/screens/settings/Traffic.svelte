<script lang="ts">
  // What the server sends to each device (FR-1507), while this is shown.
  import { untrack } from "svelte";
  import type { ClientMessage } from "../../protocol/ClientMessage";
  import type { DeviceTraffic } from "../../protocol/DeviceTraffic";

  let {
    connected,
    send,
    devices,
  }: {
    connected: boolean;
    send: (message: ClientMessage) => void;
    devices: DeviceTraffic[] | undefined;
  } = $props();

  // @req FR-1507
  $effect(() => {
    if (!connected) return;
    untrack(() => send({ type: "WatchTraffic", on: true }));
    return () => untrack(() => send({ type: "WatchTraffic", on: false }));
  });

  function rate(bytes: number): string {
    return bytes < 1024 ? `${bytes} B/s` : `${(bytes / 1024).toFixed(1)} KB/s`;
  }
</script>

<h2>Performance</h2>
<p>Sent to each device in the last 10 seconds.</p>
{#if devices}
  <table>
    <thead>
      <tr><th scope="col">Device</th><th scope="col">Bytes</th><th scope="col">Full states</th></tr>
    </thead>
    <tbody>
      {#each devices as device, i (i)}
        <tr>
          <th scope="row">{device.name}{device.own ? " (this device)" : ""}</th>
          <td class="mono">{rate(device.bytes_per_s)}</td>
          <td class="mono">{device.full_states}</td>
        </tr>
      {/each}
    </tbody>
  </table>
{:else}
  <p>Waiting for the server …</p>
{/if}

<style>
  table {
    border-collapse: collapse;
  }
  th,
  td {
    text-align: left;
    padding: 0.25rem 1rem 0.25rem 0;
  }
</style>
