<script lang="ts">
  // The group channels of one group, beside the patch (US-113 to US-119,
  // FR-350 to FR-365; board Setup): the channels with their kind and how many
  // fixtures they drive, the channels only some fixtures have, a new own
  // channel, and for the open channel its routing per fixture, its
  // processing and the buttons to return to automatic or to delete it.
  import type { Attribute } from "../../protocol/Attribute";
  import type { ClientMessage } from "../../protocol/ClientMessage";
  import type { GroupChannelState } from "../../protocol/GroupChannelState";
  import type { Processing } from "../../protocol/Processing";
  import type { State } from "../../protocol/State";
  import {
    channelKindLabel,
    groupChannelLabel,
    processingLabel,
    routedLabel,
  } from "../../lib/mixing";
  import { routeOptions } from "../../lib/channelnames";
  import { groupColour } from "../../lib/setup";
  import type { View } from "../../lib/shell";
  import Panel from "../Panel.svelte";

  let {
    show,
    group,
    send,
    select,
    open,
    mode,
    close,
  }: {
    show: State;
    group: string;
    send: (message: ClientMessage) => void;
    select: (ids: number[]) => void;
    open: (view: View) => void;
    mode: "sheet" | "drawer" | "side";
    close: () => void;
  } = $props();

  let picked: string | null = $state(null);
  let creating = $state(false);
  let ownName = $state("");

  const members = $derived(show.groups.find((g) => g.name === group)?.fixtures ?? []);
  const gstate = $derived(show.group_channels?.find((g) => g.group === group));
  const channels = $derived(gstate?.channels ?? []);
  const current = $derived(channels.find((c) => c.name === picked) ?? channels[0]);

  const fixtureName = (id: number) => show.fixtures.find((f) => f.id === id)?.name ?? `#${id}`;
  const value = (event: Event) => Number((event.target as HTMLInputElement).value);

  // @req FR-357, FR-358, FR-359
  function route(c: GroupChannelState, fixture: number, change: Partial<ChannelRoute>) {
    const old = c.routes.find((r) => r.fixture === fixture);
    if (!old) return;
    send({ type: "SetChannelRoute", group, channel: c.name, route: { ...old, ...change } });
  }
  type ChannelRoute = GroupChannelState["routes"][number];

  // @req FR-362, FR-363, FR-364
  function process(c: GroupChannelState, change: Partial<Processing>) {
    send({
      type: "SetProcessing",
      group,
      channel: c.name,
      processing: { ...c.processing, ...change },
    });
  }

  // @req FR-354
  function create(event: SubmitEvent) {
    event.preventDefault();
    const name = ownName.trim();
    if (name === "") return;
    send({ type: "CreateGroupChannel", group, name });
    picked = name;
    ownName = "";
    creating = false;
  }

  const hint = $derived(
    current === undefined
      ? ""
      : current.kind === "Own"
        ? "An own group channel drives nothing until you choose a channel per fixture, e.g. “Warm” → White on some fixtures and Amber on others."
        : `Set automatically to each fixture’s ${current.label ?? current.attribute ?? current.name} channel. Change a row to route it elsewhere, scale it down, invert it, or choose “not routed” to leave that fixture out.`,
  );
</script>

{#snippet body()}
  <div class="dock-body">
    <div class="chlist">
      <span class="label">Group channels</span>
      {#each channels as c (c.name)}
        <!-- @req FR-356 -->
        <button
          type="button"
          class={["channel", { on: current?.name === c.name }]}
          onclick={() => (picked = c.name)}
        >
          <!-- @req FR-714 -->
          <span class="cname">{groupChannelLabel(c)}</span>
          <span class={["badge", channelKindLabel(c)]}>{channelKindLabel(c)}</span>
          <span class={["mono", "routed", { partial: c.routes.some((r) => r.attribute === null) }]}>
            {routedLabel(c)}
          </span>
        </button>
      {:else}
        <p class="hint">No channel shared by the fixtures of this group yet.</p>
      {/each}
      <!-- @req FR-354 -->
      {#if creating}
        <form class="new" onsubmit={create}>
          <!-- svelte-ignore a11y_autofocus -->
          <input
            aria-label="Name of the new group channel"
            placeholder="Warm"
            bind:value={ownName}
            autofocus
          />
          <button type="submit" class="primary" disabled={ownName.trim() === ""}>Create</button>
          <button type="button" onclick={() => (creating = false)}>Cancel</button>
        </form>
      {:else}
        <button type="button" class="dashed" onclick={() => (creating = true)}>
          + New group channel
        </button>
      {/if}
      <!-- @req FR-352, FR-353 -->
      {#if gstate && gstate.offered.length > 0}
        <div class="offered">
          <span class="hint">Only some fixtures have these. Add as group channel:</span>
          <div class="chips">
            {#each gstate.offered as offered (offered.attribute)}
              <button
                type="button"
                onclick={() =>
                  send({ type: "AddGroupChannel", group, attribute: offered.attribute })}
              >
                + {offered.label ?? offered.attribute}
                <span class="muted">{offered.fixtures} of {offered.of}</span>
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </div>

    {#if current}
      <div class="routing" aria-label={`Routing of ${groupChannelLabel(current)}`}>
        <div class="rhead">
          <span class="label">Routing of</span><strong>{groupChannelLabel(current)}</strong>
        </div>
        <!-- @req FR-357, FR-358, FR-359 -->
        <table>
          <thead>
            <tr>
              <th scope="col" class="c1">Fixture</th>
              <th scope="col" class="c2">Drives channel</th>
              <th scope="col" class="c3">Scale</th>
              <th scope="col" class="c4">Inv.</th>
            </tr>
          </thead>
          <tbody>
            {#each current.routes as r (r.fixture)}
              <tr>
                <th scope="row" class={{ unrouted: r.attribute === null }}>
                  {fixtureName(r.fixture)}
                </th>
                <td>
                  <select
                    aria-label={`Channel of ${fixtureName(r.fixture)}`}
                    value={r.attribute ?? ""}
                    onchange={(e) => {
                      const v = (e.target as HTMLSelectElement).value;
                      route(current, r.fixture, { attribute: v === "" ? null : (v as Attribute) });
                    }}
                  >
                    <option value="">Not routed</option>
                    <!-- @req FR-714 -->
                    {#each routeOptions(show, r.fixture) as o (o.value)}
                      <option value={o.value}>{o.label}</option>
                    {/each}
                  </select>
                </td>
                <td>
                  <input
                    class="mono"
                    type="number"
                    min="0"
                    max="100"
                    aria-label={`Scale of ${fixtureName(r.fixture)} in percent`}
                    value={r.scale}
                    onchange={(e) => route(current, r.fixture, { scale: value(e) })}
                  />
                </td>
                <td class="inv">
                  <input
                    type="checkbox"
                    aria-label={`Invert for ${fixtureName(r.fixture)}`}
                    checked={r.invert}
                    onchange={(e) =>
                      route(current, r.fixture, {
                        invert: (e.target as HTMLInputElement).checked,
                      })}
                  />
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
        <span class="hint">{hint}</span>

        <!-- @req FR-362, FR-363, FR-364, FR-365, FR-543 -->
        <div class="processing">
          <div class="phead">
            <strong>Processing</strong>
            <button type="button" class="link" onclick={() => open("Signal flow")}>
              See in Signal flow
            </button>
          </div>
          <div class="sliders">
            <label>
              Limit
              <input
                type="range"
                min="0"
                max="100"
                value={current.processing.limit}
                onchange={(e) => process(current, { limit: value(e) })}
              />
              <output class="mono">{current.processing.limit}%</output>
            </label>
            <label>
              Curve
              <select
                value={current.processing.curve}
                onchange={(e) =>
                  process(current, {
                    curve: (e.target as HTMLSelectElement).value as Processing["curve"],
                  })}
              >
                <option value="Linear">Linear</option>
                <option value="SCurve">S-curve</option>
                <option value="Square">Square</option>
                <option value="Root">Root</option>
              </select>
              <input
                type="range"
                min="0"
                max="100"
                aria-label="Curve strength"
                value={current.processing.strength}
                onchange={(e) => process(current, { strength: value(e) })}
              />
            </label>
            <label>
              Smooth
              <input
                type="range"
                min="0"
                max="5000"
                step="100"
                value={current.processing.smooth_ms}
                onchange={(e) => process(current, { smooth_ms: value(e) })}
              />
              <output class="mono">{current.processing.smooth_ms / 1000} s</output>
            </label>
          </div>
          <span class="note">
            {processingLabel(current.processing) !== ""
              ? `Every control that sends to ${groupChannelLabel(current)}: ${processingLabel(current.processing)}. Applied before the fixtures get the value.`
              : "Applied to everything that sends to this group channel, before the fixtures get the value."}
          </span>
        </div>

        <div class="buttons">
          <!-- @req FR-361 -->
          {#if current.kind !== "Own" && current.changed}
            <button
              type="button"
              onclick={() => send({ type: "ResetGroupChannel", group, channel: current.name })}
            >
              Back to automatic
            </button>
          {/if}
          <!-- @req FR-355 -->
          {#if current.kind !== "Automatic"}
            <button
              type="button"
              class="danger"
              onclick={() => {
                send({ type: "DeleteGroupChannel", group, channel: current.name });
                picked = null;
              }}
            >
              Delete group channel
            </button>
          {/if}
        </div>
      </div>
    {/if}
  </div>
  <div class="dock-foot">
    <button type="button" class="grow" onclick={() => open("Channels")}>Show in Channels</button>
    <button type="button" class="grow" onclick={() => select(members)}>Select fixtures</button>
  </div>
{/snippet}

{#if mode === "side"}
  <aside class="dock groups" aria-label="Group channels">
    <div class="dock-head head">
      <span class="swatch" style:background={groupColour(show, group)}></span>
      <div class="titles">
        <h2>Group {group}</h2>
        <span class="sub">
          {members.length} fixtures · group channels pass their value on to the fixtures
        </span>
      </div>
      <button type="button" class="close" aria-label="Close group channels" onclick={close}>
        ×
      </button>
    </div>
    {@render body()}
  </aside>
{:else}
  <Panel title={`Group ${group}`} {mode} onclose={close}>
    {@render body()}
  </Panel>
{/if}

<style>
  .groups {
    width: 380px;
  }
  .head {
    flex-direction: row;
    align-items: center;
    gap: 10px;
  }
  .swatch {
    width: 12px;
    height: 12px;
    border-radius: 3px;
  }
  .titles {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .close {
    width: 40px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: 18px;
  }
  .label {
    font-size: var(--fs-label);
    font-weight: 600;
    color: var(--muted);
  }
  .chlist {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .channel {
    justify-content: flex-start;
    gap: 10px;
    min-height: 44px;
    padding: 0 12px;
    font-size: var(--fs);
    font-weight: 400;
    text-align: left;
  }
  .channel.on {
    background: var(--accent-bg);
    border-color: var(--accent);
  }
  .cname {
    font-weight: 600;
  }
  .badge {
    padding: 2px 6px;
    border-radius: 4px;
    font-size: 11px;
    font-weight: 700;
    background: var(--kind-group-bg);
    color: var(--kind-group-channel);
  }
  .badge.own {
    background: var(--own-bg);
    color: var(--own-text);
  }
  .badge.changed {
    background: var(--warn-bg);
    color: var(--warn-text);
  }
  .routed {
    margin-left: auto;
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .routed.partial {
    color: var(--warn-text);
    padding: 1px 6px;
    border-radius: 5px;
    background: var(--warn-bg);
  }
  .dashed {
    min-height: 40px;
    border-style: dashed;
    background: transparent;
    color: var(--accent-text);
  }
  .new {
    display: flex;
    gap: 6px;
  }
  .new input {
    flex: 1;
  }
  .offered {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 4px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chips button {
    min-height: 32px;
    padding: 0 10px;
    font-size: var(--fs-small);
    font-weight: 400;
  }
  .muted {
    color: var(--muted);
  }
  .routing {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--surface-inset);
  }
  .rhead {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  table {
    width: 100%;
    border-collapse: separate;
    border-spacing: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    font-size: var(--fs-small);
  }
  th {
    padding: 6px 8px;
    text-align: left;
    color: var(--muted);
    font-weight: 600;
    border-bottom: 1px solid var(--line);
  }
  tbody th {
    color: var(--text);
    border-bottom: 1px solid var(--line-soft);
  }
  tbody th.unrouted {
    color: var(--faint);
  }
  td {
    padding: 4px 6px;
    border-bottom: 1px solid var(--line-soft);
  }
  .c1 {
    width: 26%;
  }
  .c2 {
    width: 38%;
  }
  .c3 {
    width: 22%;
  }
  .c4,
  .inv {
    width: 14%;
    text-align: center;
  }
  td select,
  td input:not([type="checkbox"]) {
    width: 100%;
    height: 32px;
    padding: 0 4px;
    font-size: var(--fs-small);
  }
  td input[type="number"] {
    text-align: right;
  }
  .inv input {
    width: 18px;
    height: 18px;
  }
  .processing {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    border: 1px dashed var(--kind-processing);
    border-radius: var(--radius);
  }
  .phead {
    display: flex;
    align-items: center;
    justify-content: space-between;
    color: var(--accent-bright);
    font-size: var(--fs-small);
  }
  .link {
    min-height: 32px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--info);
    font-size: var(--fs-small);
    font-weight: 400;
  }
  .sliders {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .sliders label {
    display: grid;
    grid-template-columns: 4.5rem 1fr auto;
    align-items: center;
    gap: 8px;
  }
  .sliders label select {
    grid-column: 2;
    height: 36px;
    font-size: 13px;
  }
  .sliders label select + input {
    grid-column: 3;
    width: 80px;
  }
  .note {
    font-size: 11px;
    line-height: 1.4;
    color: var(--muted);
  }
  .buttons {
    display: flex;
    gap: var(--gap);
  }
  .buttons button {
    flex: 1;
  }
  .grow {
    flex: 1;
    min-height: 44px;
  }
</style>
