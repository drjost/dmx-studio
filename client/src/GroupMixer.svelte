<script lang="ts">
  // Mute, solo and group master per group, and the group channels of a
  // group with routing, processing and a fader set by hand (US-113 to
  // US-119; ADR-0060). A standalone block, so that the shell can place it
  // in the Setup group header later (ADR-0063).
  import type { Attribute } from "./protocol/Attribute";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { GroupChannelState } from "./protocol/GroupChannelState";
  import type { MuteTarget } from "./protocol/MuteTarget";
  import type { Processing } from "./protocol/Processing";
  import type { State } from "./protocol/State";
  import {
    channelKindLabel,
    groupChannelFaderMessage,
    groupDarkness,
    groupMaster,
    groupMasterMessage,
    isMuted,
    isSoloed,
    muteMessage,
    offeredLabel,
    groupChannelLabel,
    processingLabel,
    routedLabel,
    soloMessage,
  } from "./lib/mixing";
  import { mapColumnOfGroupChannel } from "./lib/chains";
  import ChainView from "./ChainView.svelte";
  import Panel from "./screens/Panel.svelte";
  import ColourSwatch from "./components/ColourSwatch.svelte";
  import {
    COLOUR_CHANNEL,
    groupColourMessages,
    groupColourOf,
    hasGroupColour,
  } from "./lib/groupcolour";
  import { cssColour } from "./lib/palettes";

  let { show, send }: { show: State; send: (message: ClientMessage) => void } = $props();

  /** The group whose channels are open, and the channel open in it. */
  let open: string | null = $state(null);
  let channel: string | null = $state(null);
  let ownName = $state("");
  /** The Session column whose chain is open from "Map" (FR-489). */
  let mapping: string | undefined = $state();

  const channels = $derived(show.group_channels?.find((g) => g.group === open));
  const current = $derived(channels?.channels.find((c) => c.name === channel));

  function target(name: string): MuteTarget {
    return { kind: "Group", name };
  }

  function fixtureName(id: number): string {
    return show.fixtures.find((f) => f.id === id)?.name ?? `#${id}`;
  }

  function attributesOf(id: number): Attribute[] {
    return [...new Set(show.fixtures.find((f) => f.id === id)?.channels ?? [])];
  }

  function channelCount(group: string): number {
    return show.group_channels?.find((g) => g.group === group)?.channels.length ?? 0;
  }

  function handText(group: string, name: string): string {
    const level = handLevel(group, name);
    return level === null ? "–" : `${Math.round(level)} %`;
  }

  function handLevel(group: string, name: string): number | null {
    return show.group_hand?.find((h) => h.group === group && h.channel === name)?.level ?? null;
  }

  // @req FR-357, FR-358, FR-359
  function route(
    group: string,
    c: GroupChannelState,
    fixture: number,
    change: Partial<GroupChannelState["routes"][number]>,
  ) {
    const old = c.routes.find((r) => r.fixture === fixture);
    if (!old) return;
    send({ type: "SetChannelRoute", group, channel: c.name, route: { ...old, ...change } });
  }

  // @req FR-362, FR-363, FR-364
  function process(group: string, c: GroupChannelState, change: Partial<Processing>) {
    send({
      type: "SetProcessing",
      group,
      channel: c.name,
      processing: { ...c.processing, ...change },
    });
  }

  // @req FR-354
  function create(event: SubmitEvent, group: string) {
    event.preventDefault();
    send({ type: "CreateGroupChannel", group, name: ownName });
    channel = ownName.trim();
    ownName = "";
  }

  const value = (event: Event) => Number((event.target as HTMLInputElement).value);
</script>

<section>
  <h2>Group mixer</h2>
  {#if show.groups.length === 0}
    <p class="empty">No groups yet.</p>
  {:else}
    <ul class="list mixer">
      {#each show.groups as group (group.name)}
        <li class={{ dark: groupDarkness(show, group.name) !== null }}>
          <span class="grow">{group.name}</span>
          {#if hasGroupColour(show, group.name)}
            <!-- @req FR-725 -->
            {const shown = $derived(cssColour(groupColourOf(show, group.name)))}
            <ColourSwatch
              colour={shown}
              value={shown === "#000000" ? "#ffffff" : shown}
              label={`${group.name} › ${COLOUR_CHANNEL}`}
              size={28}
              onpick={(c) => {
                for (const m of groupColourMessages(group.name, c)) send(m);
              }}
            />
          {/if}
          <!-- @req FR-370 -->
          {#if groupDarkness(show, group.name)}<span class="tag">
              {groupDarkness(show, group.name)}
            </span>{/if}
          <!-- @req FR-366, FR-367 -->
          <button
            class={["ms", { on: isMuted(show, target(group.name)) }]}
            aria-pressed={isMuted(show, target(group.name))}
            title="Mute: the group gives no light (programming stays)"
            onclick={() =>
              send(muteMessage(target(group.name), !isMuted(show, target(group.name))))}
          >
            M
          </button>
          <button
            class={["ms", "solo", { on: isSoloed(show, target(group.name)) }]}
            aria-pressed={isSoloed(show, target(group.name))}
            title="Solo: only soloed groups and fixtures give light"
            onclick={() =>
              send(soloMessage(target(group.name), !isSoloed(show, target(group.name))))}
          >
            S
          </button>
          <!-- @req FR-541 -->
          <label class="master">
            <span class="visually-hidden">Group master {group.name}</span>
            <input
              type="range"
              min="0"
              max="100"
              step="1"
              value={groupMaster(show, group.name)}
              oninput={(e) => send(groupMasterMessage(group.name, value(e)))}
            />
            <output>{Math.round(groupMaster(show, group.name))} %</output>
          </label>
          <!-- @req FR-356 -->
          <button
            aria-expanded={open === group.name}
            onclick={() => {
              open = open === group.name ? null : group.name;
              channel = null;
            }}
          >
            {channelCount(group.name)}
            {channelCount(group.name) === 1 ? "channel" : "channels"}
          </button>
          <!-- @req FR-489 -->
          {#if mapColumnOfGroupChannel(show, group.name)}
            <button
              title="Map: let an animation or macro of this column move these channels"
              onclick={() => (mapping = mapColumnOfGroupChannel(show, group.name))}
            >
              Map
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if open && channels}
    <div class="panel" aria-label={`Group channels of ${open}`}>
      <h3>Group channels · {open}</h3>
      <ul class="list">
        {#each channels.channels as c (c.name)}
          <li class={{ picked: channel === c.name }}>
            <button class="pick" onclick={() => (channel = channel === c.name ? null : c.name)}>
              <!-- @req FR-714 -->
              <span class="grow">{groupChannelLabel(c)}</span>
              <span class="meta">{channelKindLabel(c)} · {routedLabel(c)}</span>
            </button>
          </li>
        {/each}
      </ul>
      <!-- @req FR-352, FR-353 -->
      {#if channels.offered.length > 0}
        <p class="hint">Only some fixtures have these – add as group channel:</p>
        <div class="toolbar">
          {#each channels.offered as offered (offered.attribute)}
            <button
              onclick={() =>
                send({ type: "AddGroupChannel", group: open!, attribute: offered.attribute })}
            >
              + {offeredLabel(offered)}
            </button>
          {/each}
        </div>
      {/if}
      <!-- @req FR-354 -->
      <form onsubmit={(e) => create(e, open!)}>
        <label class="wide">
          New own channel <input bind:value={ownName} placeholder="Warm" />
        </label>
        <button type="submit" disabled={ownName.trim() === ""}>Create</button>
      </form>

      {#if current}
        <h3>{groupChannelLabel(current)}</h3>
        <!-- @req FR-379 -->
        <label class="fader">
          <span>Set by hand</span>
          <input
            type="range"
            min="0"
            max="100"
            step="1"
            value={handLevel(open, current.name) ?? 0}
            oninput={(e) => send(groupChannelFaderMessage(open!, current.name, value(e)))}
          />
          <output>{handText(open, current.name)}</output>
          <button
            disabled={handLevel(open, current.name) === null}
            onclick={() => send(groupChannelFaderMessage(open!, current.name, null))}
          >
            Release
          </button>
        </label>
        <!-- @req FR-362, FR-363, FR-364, FR-365, FR-543 -->
        <p class="hint">
          Processing, applied before the fixtures get the value: {processingLabel(
            current.processing,
          ) || "none"}
        </p>
        <label class="fader">
          <span>Limit</span>
          <input
            type="range"
            min="0"
            max="100"
            value={current.processing.limit}
            onchange={(e) => process(open!, current, { limit: value(e) })}
          />
          <output>{current.processing.limit} %</output>
        </label>
        <label class="fader">
          <span>Curve</span>
          <select
            value={current.processing.curve}
            onchange={(e) =>
              process(open!, current, {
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
            onchange={(e) => process(open!, current, { strength: value(e) })}
          />
          <output>{current.processing.strength} %</output>
        </label>
        <label class="fader">
          <span>Smooth</span>
          <input
            type="range"
            min="0"
            max="5000"
            step="100"
            value={current.processing.smooth_ms}
            onchange={(e) => process(open!, current, { smooth_ms: value(e) })}
          />
          <output>{current.processing.smooth_ms / 1000} s</output>
        </label>
        <!-- @req FR-357, FR-358, FR-359 -->
        <table class="routes">
          <thead>
            <tr><th>Fixture</th><th>Drives channel</th><th>Scale</th><th>Inv.</th></tr>
          </thead>
          <tbody>
            {#each current.routes as r (r.fixture)}
              <tr>
                <td>{fixtureName(r.fixture)}</td>
                <td>
                  <select
                    aria-label={`Channel of ${fixtureName(r.fixture)}`}
                    value={r.attribute ?? ""}
                    onchange={(e) => {
                      const v = (e.target as HTMLSelectElement).value;
                      route(open!, current, r.fixture, {
                        attribute: v === "" ? null : (v as Attribute),
                      });
                    }}
                  >
                    <option value="">not routed</option>
                    {#each attributesOf(r.fixture) as a (a)}
                      <option value={a}>{a}</option>
                    {/each}
                  </select>
                </td>
                <td>
                  <input
                    type="number"
                    min="0"
                    max="100"
                    aria-label={`Scale of ${fixtureName(r.fixture)}`}
                    value={r.scale}
                    onchange={(e) => route(open!, current, r.fixture, { scale: value(e) })}
                  />
                </td>
                <td>
                  <input
                    type="checkbox"
                    aria-label={`Invert ${fixtureName(r.fixture)}`}
                    checked={r.invert}
                    onchange={(e) =>
                      route(open!, current, r.fixture, {
                        invert: (e.target as HTMLInputElement).checked,
                      })}
                  />
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
        <div class="actions">
          <!-- @req FR-361 -->
          {#if current.kind !== "Own"}
            <button
              disabled={!current.changed}
              onclick={() =>
                send({ type: "ResetGroupChannel", group: open!, channel: current.name })}
            >
              Back to automatic
            </button>
          {/if}
          <!-- @req FR-355 -->
          {#if current.kind !== "Automatic"}
            <button
              class="danger"
              onclick={() => {
                send({ type: "DeleteGroupChannel", group: open!, channel: current.name });
                channel = null;
              }}
            >
              Delete group channel
            </button>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</section>

{#if mapping}
  <Panel title="Chain of {mapping}" mode="drawer" onclose={() => (mapping = undefined)}>
    <ChainView {show} {send} column={mapping} compact />
  </Panel>
{/if}

<style>
  /* Shared tokens and base styles: app.css (ADR-0042). */
  .mixer li {
    flex-wrap: wrap;
    gap: var(--gap);
  }
  .mixer li .grow {
    flex: 1 1 7rem;
    min-width: 5rem;
  }
  .mixer li.dark .grow {
    color: var(--muted);
  }
  .tag {
    font-size: var(--fs-label);
    color: var(--danger);
    border: 1px solid var(--danger-line);
    border-radius: var(--radius);
    padding: 0 6px;
  }
  .ms {
    min-width: var(--control-h);
    padding: 0 6px;
    font-weight: 600;
  }
  .ms.on {
    background: var(--danger-bg);
    border-color: var(--danger-line);
    color: var(--danger);
  }
  .ms.solo.on {
    background: var(--accent-bg);
    border-color: var(--accent);
    color: var(--accent);
  }
  .master {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: var(--gap);
    font-weight: 400;
    letter-spacing: normal;
    text-transform: none;
  }
  .master input {
    width: 6rem;
  }
  .master output {
    min-width: 3.5em;
    font-variant-numeric: tabular-nums;
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .panel {
    margin-top: var(--gap);
    padding: var(--pad);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
  }
  .pick {
    flex: 1;
    justify-content: space-between;
    padding: 0;
    background: transparent;
    border: 0;
    text-align: left;
  }
  .picked .grow {
    color: var(--accent);
  }
  .fader {
    display: flex;
    align-items: center;
    gap: var(--gap);
  }
  .fader > span {
    min-width: 6rem;
  }
  .wide {
    flex: 1 1 9rem;
  }
  .routes {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--fs-small);
  }
  .routes th {
    text-align: left;
    color: var(--muted);
    font-weight: 500;
  }
  .routes td,
  .routes th {
    padding: 2px 4px;
    border-bottom: 1px solid var(--line);
  }
  .routes input[type="number"] {
    width: 4rem;
  }
</style>
