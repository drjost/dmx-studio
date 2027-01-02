<script lang="ts">
  // Channels (UI concept 2, US-145 to US-150; prototype board Channels):
  // every channel of a universe as a vertical fader under the block of its
  // fixture, with its function, its value before the masters, its source and
  // "Why this value?"; the group channels as blocks before the fixtures; the
  // property panel of the chosen fixture beside the faders (ADR-0060,
  // ADR-0063, ADR-0072, ADR-0093).
  import { fullOnDouble } from "../lib/doubletap";
  import FixtureProperties from "../FixtureProperties.svelte";
  import GhostMark from "../components/GhostMark.svelte";
  import ColourSwatch from "../components/ColourSwatch.svelte";
  import GroupMixer from "../GroupMixer.svelte";
  import ViewBar from "../components/ViewBar.svelte";
  import WhySheet from "../WhySheet.svelte";
  import {
    keepSearch,
    panelOpen,
    searchText,
    storePanel,
    storeTab,
    storedTab,
  } from "../lib/viewbar";
  import Panel from "./Panel.svelte";
  import "./board.css";
  import { createHold } from "../lib/hold.svelte";
  import type { Attribute } from "../protocol/Attribute";
  import type { ClientMessage } from "../protocol/ClientMessage";
  import {
    bands,
    channelsWatchMessage,
    factorText,
    faderKey,
    faderMessages,
    faderValue,
    filterBands,
    groupGhost,
    groupStrips,
    fadersShownCount,
    channelsCountText,
    CHANNELS_LEGEND,
    dmxText,
    handCount,
    isByHand,
    isLive,
    isVirtualFader,
    parseFilter,
    percent,
    pickColourMessages,
    pickerHex,
    releaseAllMessages,
    releaseMessages,
    swatch,
    type Fader,
  } from "../lib/channelsview";
  import {
    addressText,
    channelLook,
    channelPaint,
    channelSource,
    faderFraction,
    faderLabel,
    SOURCE_COLOURS,
    stripWidth,
  } from "../lib/channelsboard";
  import { groupColour } from "../lib/groupcolours";
  import {
    COLOUR_CHANNEL,
    groupColourMessages,
    groupColourOf,
    hasGroupColour,
  } from "../lib/groupcolour";
  import { BLACK_HEX, cssColour, WHITE_HEX } from "../lib/palettes";
  import { groupChannelFaderMessage, propertyMessage } from "../lib/mixing";
  import { attributesOf, levelOf } from "../lib/show";
  import type { ScreenContext } from "./context";

  let { ctx }: { ctx: ScreenContext } = $props();

  const universes = $derived(
    [
      ...new Set([
        ...ctx.show.fixtures.map((f) => f.universe),
        ...ctx.show.universes.map((u) => u.universe),
      ]),
    ].sort((a, b) => a - b),
  );
  // @req FR-1082
  let chosen = $state(Number(storedTab("Channels")));
  const universe = $derived(universes.includes(chosen) ? chosen : (universes[0] ?? 1));

  // @req FR-1083
  let filterText = $state(searchText("Channels"));
  function filterBy(text: string) {
    filterText = text;
    keepSearch("Channels", text);
  }
  let usedOnly = $state(true);
  let view = $state<"Both" | "Groups" | "Fixtures">("Both");
  let why: Fader | undefined = $state();
  /** The fixture whose properties were asked for last; until then the first one shown. */
  let opened: number | undefined = $state();
  /** The properties beside the faders as left on this device, and the drawer (FR-1087). */
  let besideOpen = $state(panelOpen("Channels", "right", true));
  let drawerOpen = $state(false);
  let mixer = $state(false);

  // @req FR-337, NFR-042
  $effect(() => {
    if (!ctx.connected) return;
    ctx.send(channelsWatchMessage(universe));
    return () => ctx.send(channelsWatchMessage(null));
  });

  const report = $derived(ctx.channels?.universe === universe ? ctx.channels : undefined);
  // @req FR-330: values before the masters; the state's output until a report comes.
  const values = $derived(
    report?.before ??
      ctx.show.universes.find((u) => u.universe === universe)?.values ??
      new Array<number>(512).fill(0),
  );
  const filter = $derived(parseFilter(filterText));
  const shown = $derived(filterBands(ctx.show, bands(ctx.show, universe, usedOnly), filter));
  const strips = $derived(groupStrips(ctx.show, universe, filter));
  /** The blocks of the board; a run of free channels is cut at 16 channels. */
  const drawn = $derived(
    shown.flatMap((band) => {
      const make = (faders: Fader[], first: number, last: number) => ({
        band,
        first,
        last,
        colour: swatch(band, values, report),
        picker: pickerHex(band, values),
        faders: faders.map((fader) => ({
          fader,
          value: faderValue(values, fader, report),
          fraction: faderFraction(values, fader, report),
          factor: factorText(report, fader),
          look: channelLook(fader.attribute, fader.name ?? null),
          hand: isByHand(ctx.show, universe, fader),
          sendsLive: isLive(ctx.show, fader),
        })),
      });
      if (band.kind !== "free" || band.faders.length <= 16) {
        return [make(band.faders, band.first, band.last)];
      }
      const parts = [];
      for (let i = 0; i < band.faders.length; i += 16) {
        const part = band.faders.slice(i, i + 16);
        parts.push(
          make(
            part,
            part[0]?.addresses[0] ?? band.first,
            part[part.length - 1]?.addresses[0] ?? band.last,
          ),
        );
      }
      return parts;
    }),
  );
  const handSet = $derived(handCount(ctx.show));
  const groupFaders = $derived(ctx.show.group_hand?.length ?? 0);
  const live = $derived(ctx.show.live?.length ?? 0);
  const fadersShown = $derived(
    fadersShownCount(
      view,
      drawn.reduce((n, b) => n + b.faders.length, 0),
      strips.reduce((n, g) => n + g.channels.length, 0),
    ),
  );

  // The property panel of the board is open from the start for the first fixture.
  const firstFixture = $derived(shown.find((b) => b.kind === "fixtures")?.fixtures[0]?.id ?? null);
  const current = $derived(opened ?? firstFixture);
  const side = $derived(ctx.panels === "side");
  const propertiesShown = $derived(current !== null && (side ? besideOpen : drawerOpen));

  // @req FR-1087, FR-1096
  function showProperties(open: boolean) {
    if (side) {
      besideOpen = open;
      storePanel("Channels", "right", open);
    } else drawerOpen = open;
  }

  // @req FR-331, FR-1096
  function properties(id: number | undefined) {
    if (id === undefined) return;
    opened = id;
    showProperties(true);
  }

  function sendAll(messages: ClientMessage[]) {
    for (const m of messages) ctx.send(m);
  }

  // @req FR-1506
  const hold = createHold();
  const groupKey = (group: string, channel: string) => `group/${group}/${channel}`;
  const groupByte = (group: string, channel: string) =>
    Math.round(
      (strips.find((s) => s.group === group)?.channels.find((c) => c.name === channel)?.level ??
        0) * 2.55,
    );

  // @req FR-1584
  function leftAlone(group: string, channel: string): string {
    const routes =
      ctx.show.group_channels
        ?.find((g) => g.group === group)
        ?.channels.find((c) => c.name === channel)?.routes ?? [];
    const names = routes
      .filter((r) => r.attribute === null)
      .flatMap((r) => ctx.show.fixtures.filter((f) => f.id === r.fixture).map((f) => f.name));
    return names.length ? `Left alone: ${names.join(", ")}` : "";
  }

  // @req FR-339
  function move(fader: Fader, event: Event) {
    const value = Number((event.target as HTMLInputElement).value);
    hold.move(
      faderKey(universe, fader),
      value,
      () => faderValue(values, fader, report) ?? undefined,
    );
    sendAll(faderMessages(universe, fader, value));
  }

  // @req FR-345, FR-1584
  function moveGroup(group: string, channel: string, event: Event) {
    const value = Number((event.target as HTMLInputElement).value);
    hold.move(groupKey(group, channel), value, () => groupByte(group, channel));
    const level = Math.round(value / 2.55);
    ctx.send(groupChannelFaderMessage(group, channel, level));
  }

  // Interim (Q-277): several fixtures selected in Setup set at once.
  const attributes = $derived(attributesOf(ctx.show, ctx.selection));
  function setSelected(attribute: Attribute, event: Event) {
    const level = Number((event.target as HTMLInputElement).value);
    // @req FR-535
    hold.move(`selected/${attribute}`, level, () => levelOf(ctx.show, ctx.selection, attribute));
    ctx.send(propertyMessage(ctx.selection, attribute, level));
  }
</script>

{#snippet filters()}
  <!-- @req FR-334 -->
  <div class="seg" role="group" aria-label="Show channels">
    <button type="button" aria-pressed={usedOnly} onclick={() => (usedOnly = true)}>
      Used only
    </button>
    <button type="button" aria-pressed={!usedOnly} onclick={() => (usedOnly = false)}>
      All 512
    </button>
  </div>
  <!-- @req FR-344 -->
  <div class="seg" role="group" aria-label="Show">
    {#each ["Both", "Groups", "Fixtures"] as const as v (v)}
      <button type="button" aria-pressed={view === v} onclick={() => (view = v)}>{v}</button>
    {/each}
  </div>
{/snippet}

{#snippet count()}
  <!-- @req FR-1595, FR-640 -->
  <span aria-live="polite">{channelsCountText(fadersShown, handSet, groupFaders, live)}</span>
{/snippet}

{#snippet legend()}
  <!-- @req FR-640, FR-1086 -->
  <span class="legend"><span class="hdot"></span>{CHANNELS_LEGEND.hand}</span>
  <span class="legend"><span class="mono chip16">16</span>{CHANNELS_LEGEND.wide}</span>
{/snippet}

<div class="board-root channels">
  <div class="body">
    <!-- @req FR-1080, FR-1090, FR-1095 -->
    <ViewBar
      label="Channels"
      tabs={{
        label: "Universe",
        items: (universes.length > 0 ? universes : [1]).map((u) => ({
          id: String(u),
          label: `Universe ${u}`,
        })),
        chosen: String(universe),
        onPick: (id) => {
          chosen = Number(id);
          storeTab("Channels", id);
        },
      }}
      {filters}
      search={{
        label: "Filter fixtures",
        placeholder: "Name, type, group or channels 1–24",
        value: filterText,
        oninput: filterBy,
        clearLabel: "Clear filter",
      }}
      status={count}
      actions={[
        { label: "Group mixer", run: () => (mixer = true) },
        {
          label: "Release all",
          disabled: handSet + groupFaders + live === 0,
          run: () => sendAll(releaseAllMessages(ctx.show)),
        },
      ]}
      help={legend}
      right={[
        {
          label: "Properties",
          pressed: propertiesShown,
          disabled: current === null,
          onToggle: () => showProperties(!propertiesShown),
        },
      ]}
    />

    <div class="work">
      <section class="blocks" aria-label="Faders">
        {#if shown.length === 0 && (view !== "Both" ? view === "Fixtures" : strips.length === 0)}
          <div class="nomatch">
            {filter.kind === "none"
              ? "No fixtures in this universe. Add them under Setup or switch to “All 512”."
              : `Nothing matches “${filterText.trim()}”.`}
          </div>
        {/if}
        <div class="row">
          {#if view !== "Fixtures"}
            {#each strips as strip (strip.group)}
              {const colour = $derived(groupColour(ctx.show, strip.group))}
              <section class="block group" aria-label={`Group ${strip.group}`}>
                <div class="head" style={`border-bottom-color: ${colour}`}>
                  <span class="name">Group {strip.group}</span>
                  <span class="sub teal">group channels · {strip.fixtures} fixtures</span>
                </div>
                <div class="chans">
                  {#if hasGroupColour(ctx.show, strip.group)}
                    <!-- @req FR-725 -->
                    {const shown = $derived(cssColour(groupColourOf(ctx.show, strip.group)))}
                    <div class="chan colourchan" style="width: 58px">
                      <ColourSwatch
                        colour={shown}
                        value={shown === BLACK_HEX ? WHITE_HEX : shown}
                        label={`${strip.group} › ${COLOUR_CHANNEL}`}
                        size={40}
                        onpick={(c) => sendAll(groupColourMessages(strip.group, c))}
                      />
                      <span class="label">{COLOUR_CHANNEL}</span>
                    </div>
                  {/if}
                  <!-- @req FR-345 -->
                  {#each strip.channels as c (c.name)}
                    <!-- @req FR-714 -->
                    {const look = $derived(channelLook(c.attribute, c.label ?? c.name))}
                    <!-- @req FR-1560: what the fader holds, so that the percent follows it. -->
                    {const held = $derived(
                      hold.show<number | undefined>(groupKey(strip.group, c.name), undefined),
                    )}
                    {const byte = $derived(held ?? Math.round((c.level ?? 0) * 2.55))}
                    {const set = $derived(held !== undefined || c.level !== null)}
                    {const fraction = $derived(byte / 255)}
                    {const paint = $derived(channelPaint(look, fraction))}
                    {const alone = $derived(leftAlone(strip.group, c.name))}
                    <div
                      class="chan"
                      style={`width: 58px; background: ${paint.tint}`}
                      title={alone || undefined}
                    >
                      <div
                        class="disc"
                        style={`background: ${paint.disc}; box-shadow: ${paint.glow}`}
                      >
                        {#if look.icon}
                          <svg
                            width="24"
                            height="24"
                            viewBox="0 0 24 24"
                            fill="none"
                            stroke={paint.iconColour}
                            stroke-width="2"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true"
                          >
                            <path d={look.icon}></path>
                          </svg>
                        {/if}
                      </div>
                      <span
                        class="label"
                        style={`color: ${look.light ? look.colour : "var(--label)"}; font-weight: ${look.light ? 700 : 500}`}
                      >
                        {look.label}
                      </span>
                      <div class="fwrap">
                        <!-- @req FR-1405 -->
                        {const ghost = $derived(
                          groupGhost(report?.group_levels, strip.group, c.name, c.level),
                        )}
                        {#if ghost}<GhostMark {ghost} vertical />{/if}
                        <input
                          class="fader fader-vertical"
                          type="range"
                          min="0"
                          max="255"
                          step="1"
                          aria-label={`${strip.group} › ${c.label ?? c.name}`}
                          style={`accent-color: ${look.colour}; --fader-fill: ${look.colour}`}
                          value={byte}
                          {@attach fullOnDouble()}
                          oninput={(e) => moveGroup(strip.group, c.name, e)}
                        />
                      </div>
                      <span class="mono val" style={`color: ${set ? look.colour : "var(--muted)"}`}>
                        {set
                          ? `${Math.round(held === undefined ? (c.level ?? 0) : held / 2.55)}%`
                          : "–"}
                      </span>
                      <span class="mono dmxsub">{set ? byte : "not sending"}</span>
                      <span class="src" style="color: var(--kind-group-channel); font-weight: 600">
                        {set ? `To ${strip.fixtures} fixtures` : ""}
                      </span>
                      {#if alone}
                        <!-- @req FR-1584 -->
                        <span class="alone">{alone}</span>
                      {/if}
                      {#if set}
                        <!-- @req FR-1593, NFR-043 -->
                        <button
                          type="button"
                          class="release"
                          aria-label={`Release ${strip.group} › ${c.label ?? c.name}`}
                          title="Release: give the channel back to its sources"
                          onclick={() =>
                            ctx.send(groupChannelFaderMessage(strip.group, c.name, null))}
                        >
                          {@render releaseIcon()}
                        </button>
                      {:else}
                        <span class="spacer"></span>
                      {/if}
                      <span class="mono addr">
                        <span
                          class="adot"
                          style={`background: ${set ? "var(--kind-group-channel)" : "transparent"}`}
                        ></span>group
                      </span>
                    </div>
                  {:else}
                    <p class="nogroup">No group channels.</p>
                  {/each}
                </div>
              </section>
            {/each}
          {/if}

          {#if view !== "Groups"}
            {#each drawn as block, i (`${block.band.kind}-${block.first}-${i}`)}
              {const band = $derived(block.band)}
              {const isSel = $derived(
                band.kind === "fixtures" && band.fixtures.some((f) => f.id === current),
              )}
              <section
                class={["block", { sel: isSel }]}
                aria-label={band.kind === "fixtures"
                  ? band.fixtures.map((f) => f.name).join(" + ")
                  : `Free ${block.first}`}
              >
                {#if band.kind === "fixtures"}
                  <!-- @req FR-331, FR-332, FR-349 -->
                  <div class="headwrap">
                    <button
                      type="button"
                      class="head"
                      style={`border-bottom-color: ${band.colour}`}
                      title="Press or right-click for properties"
                      onclick={() => properties(band.fixtures[0]?.id)}
                      oncontextmenu={(e) => {
                        e.preventDefault();
                        properties(band.fixtures[0]?.id);
                      }}
                    >
                      <span class="line">
                        <!-- @req FR-333 -->
                        {#if block.colour}
                          <span class="mix" aria-hidden="true"></span>
                        {/if}
                        <span class="name">{band.fixtures.map((f) => f.name).join(" + ")}</span>
                      </span>
                      <span class="sub">
                        {[
                          ...new Set(band.fixtures.map((f) => f.type_name.replace(/^\S+ /, ""))),
                        ].join(", ")} · {band.first}–{band.last}{band.shared ? " · shared" : ""}
                      </span>
                    </button>
                    {#if block.colour}
                      <!-- @req FR-333, FR-724 -->
                      <div class="headswatch">
                        <ColourSwatch
                          colour={block.colour}
                          value={block.picker}
                          label={`Colour of ${band.fixtures.map((f) => f.name).join(" + ")}`}
                          size={20}
                          onpick={(c) =>
                            sendAll(
                              pickColourMessages(
                                ctx.show,
                                band.fixtures.map((f) => f.id),
                                ctx.selection,
                                c,
                              ),
                            )}
                        />
                      </div>
                    {/if}
                  </div>
                {:else}
                  <div class="head free">
                    <span class="line"><span class="name">Free</span></span>
                    <span class="sub">
                      {block.first === block.last ? block.first : `${block.first}–${block.last}`}
                    </span>
                  </div>
                {/if}
                <div class="chans">
                  {#each block.faders as { fader, value: live, fraction, factor, look, hand, sendsLive } (fader.addresses.join("/"))}
                    {const value = $derived(
                      hold.show(faderKey(universe, fader), live ?? undefined),
                    )}
                    {const paint = $derived(channelPaint(look, fraction))}
                    {const source = $derived(channelSource(report, fader, hand, ctx.show))}
                    <div
                      class="chan"
                      style={`width: ${stripWidth(fader)}px; background: ${paint.tint}`}
                      title={factor}
                    >
                      <div
                        class="disc"
                        style={`background: ${paint.disc}; box-shadow: ${paint.glow}`}
                      >
                        <!-- @req FR-335, NFR-043 -->
                        {#if look.icon}
                          <svg
                            width="24"
                            height="24"
                            viewBox="0 0 24 24"
                            fill="none"
                            stroke={paint.iconColour}
                            stroke-width="2"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true"
                          >
                            <path d={look.icon}></path>
                          </svg>
                        {/if}
                      </div>
                      <span
                        class="label"
                        style={`color: ${look.light ? look.colour : "var(--label)"}; font-weight: ${look.light ? 700 : 500}`}
                      >
                        {faderLabel(look, fader)}
                      </span>
                      <!-- @req FR-330, FR-336, FR-337 -->
                      <div class="fwrap">
                        <input
                          class="fader fader-vertical"
                          type="range"
                          min="0"
                          max={fader.max}
                          step="1"
                          aria-label={isVirtualFader(fader)
                            ? `Virtual ${look.label} of ${band.kind === "fixtures" ? band.fixtures.map((f) => f.name).join(" + ") : ""}`
                            : `Channel ${addressText(fader)} ${look.label}`}
                          style={`accent-color: ${look.colour}; --fader-fill: ${look.colour}`}
                          value={value ?? 0}
                          {@attach fullOnDouble()}
                          oninput={(e) => move(fader, e)}
                        />
                      </div>
                      <output
                        class="mono val"
                        style={`color: ${value ? look.colour : "var(--muted)"}`}
                      >
                        {value === undefined ? "–" : `${percent(value, fader.max)}%`}
                      </output>
                      <!-- @req FR-1560 -->
                      <span class="mono dmxsub">{dmxText(value ?? 0, fader.max)}</span>
                      {#if band.faders.some(isVirtualFader)}
                        <!-- @req FR-1608: on every strip, so that the faders stay level. -->
                        <span class="factor">{factor}</span>
                      {/if}
                      <!-- @req FR-338, FR-347 -->
                      <button
                        type="button"
                        class="src link"
                        title="Why this value?"
                        style={`color: ${SOURCE_COLOURS[source.kind]}; font-weight: ${source.kind === "hand" ? 700 : 500}`}
                        onclick={() => (why = fader)}
                      >
                        {source.text}
                      </button>
                      {#if hand || sendsLive}
                        <!-- @req FR-341, FR-1612, NFR-043 -->
                        <button
                          type="button"
                          class="release"
                          aria-label={isVirtualFader(fader)
                            ? `Release ${look.label}`
                            : `Release channel ${addressText(fader)}`}
                          title="Release: give the channel back to its sources"
                          onclick={() => sendAll(releaseMessages(universe, fader))}
                        >
                          {@render releaseIcon()}
                        </button>
                      {:else}
                        <span class="spacer"></span>
                      {/if}
                      <span class="mono addr">
                        <span
                          class="adot"
                          style={`background: ${hand ? "var(--kind-hand)" : "transparent"}`}
                        ></span>{addressText(fader)}
                      </span>
                    </div>
                  {/each}
                </div>
              </section>
            {/each}
          {/if}
        </div>
      </section>

      {#if current !== null && side && besideOpen}
        <FixtureProperties
          show={ctx.show}
          id={current}
          mode="side"
          send={ctx.send}
          onsetup={() => ctx.open("Setup")}
          onclose={() => showProperties(false)}
        />
      {/if}
    </div>
  </div>
</div>

{#snippet releaseIcon()}
  <svg
    width="16"
    height="16"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="2.2"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <path d="M4 12a8 8 0 1 0 2.3-5.7M4 4v5h5"></path>
  </svg>
{/snippet}

{#if why}
  <WhySheet
    show={ctx.show}
    {universe}
    fader={why}
    flow={ctx.flow}
    {report}
    mode={ctx.panels}
    send={ctx.send}
    onsignalflow={() => {
      why = undefined;
      ctx.open("Signal flow");
    }}
    onclose={() => (why = undefined)}
  />
{/if}

{#if !side && current !== null && drawerOpen}
  <FixtureProperties
    show={ctx.show}
    id={current}
    mode={ctx.panels}
    send={ctx.send}
    onsetup={() => {
      drawerOpen = false;
      ctx.open("Setup");
    }}
    onclose={() => showProperties(false)}
  />
{/if}

{#if mixer}
  <Panel title="Group mixer" mode={side ? "drawer" : ctx.panels} onclose={() => (mixer = false)}>
    <!-- @req FR-350, FR-537, FR-1597 -->
    <GroupMixer show={ctx.show} send={ctx.send} levels={report?.group_levels} />
    {#if attributes.length > 0}
      <h3>Selected fixtures ({ctx.selection.length})</h3>
      <div class="list">
        {#each attributes as attribute (attribute)}
          <label class="selrow">
            <span>{attribute}</span>
            <input
              type="range"
              min="0"
              max="100"
              step="1"
              value={hold.show(
                `selected/${attribute}`,
                levelOf(ctx.show, ctx.selection, attribute),
              )}
              {@attach fullOnDouble()}
              oninput={(e) => setSelected(attribute, e)}
            />
            <output>
              {Math.round(
                hold.show(`selected/${attribute}`, levelOf(ctx.show, ctx.selection, attribute)),
              )}%
            </output>
          </label>
        {/each}
      </div>
      <button type="button" onclick={() => ctx.select([])}>Clear selection</button>
    {/if}
  </Panel>
{/if}

<style>
  .channels {
    flex-direction: column;
    min-height: 0;
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .legend {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--b-muted);
  }
  .hdot {
    width: 8px;
    height: 8px;
    border-radius: 4px;
    background: var(--b-amber);
  }
  .chip16 {
    padding: 1px 5px;
    border-radius: 4px;
    border: 1px solid var(--b-line-2);
    color: var(--label);
  }
  .work {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .blocks {
    flex: 1;
    min-width: 0;
    overflow-x: auto;
    overflow-y: auto;
    padding: 14px 16px;
    box-sizing: border-box;
  }
  .nomatch {
    padding: 40px;
    color: var(--b-muted);
    font-size: 14px;
  }
  .row {
    display: flex;
    gap: 8px;
    height: 100%;
    min-height: 560px;
    align-items: stretch;
  }
  .block {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    border: 1px solid var(--b-line);
    border-radius: 10px;
    background: var(--b-panel);
    overflow: hidden;
  }
  .block.sel {
    border-color: var(--b-blue);
  }
  .block.group {
    border-color: var(--kind-group-line);
  }
  .head {
    height: 52px;
    padding: 0 10px;
    border: 0;
    border-bottom: 3px solid var(--b-line);
    border-radius: 0;
    background: var(--b-card);
    color: var(--b-text);
    text-align: left;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: center;
    gap: 2px;
    min-width: 0;
    min-height: 0;
    box-sizing: border-box;
    flex-shrink: 0;
  }
  .block.sel .head {
    background: var(--b-sel);
  }
  .block.group .head {
    background: var(--kind-group-bg);
  }
  .head.free {
    background: var(--b-panel);
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
    max-width: 100%;
    min-width: 0;
  }
  /* The room of the swatch in the head; the swatch itself lies over it. */
  .mix {
    width: 20px;
    height: 14px;
    flex-shrink: 0;
  }
  .headwrap {
    position: relative;
    display: flex;
    flex-direction: column;
  }
  .headswatch {
    position: absolute;
    left: 10px;
    top: 6px;
  }
  .colourchan {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding-top: 12px;
  }
  .name {
    font-weight: 700;
    font-size: 13px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sub {
    font-size: 11px;
    color: var(--b-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 100%;
  }
  .sub.teal {
    color: var(--kind-group-channel);
  }
  .chans {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .nogroup {
    margin: 12px;
    color: var(--b-muted);
    font-size: 12px;
  }
  .chan {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 10px 0 8px;
    border-left: 1px solid var(--b-line-3);
    box-sizing: border-box;
    flex-shrink: 0;
  }
  .chan:first-child {
    border-left: 0;
  }
  .disc {
    width: 40px;
    height: 40px;
    border-radius: 20px;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }
  .label {
    height: 30px;
    font-size: 11px;
    line-height: 1.3;
    text-align: center;
    padding: 0 4px;
    overflow: hidden;
    flex-shrink: 0;
  }
  .fwrap {
    position: relative;
    flex: 1;
    min-height: 140px;
    max-height: 360px;
    display: flex;
    justify-content: center;
  }
  .fader {
    writing-mode: vertical-lr;
    direction: rtl;
    width: 30px;
    height: 100%;
    margin: 0;
    padding: 0;
    cursor: ns-resize;
  }
  .val {
    font-size: 13px;
    font-weight: 600;
    min-height: 17px;
  }
  .dmxsub {
    min-height: 15px;
    font-size: 11px;
    text-align: center;
    color: var(--b-muted);
  }
  .factor {
    height: 28px;
    font-size: 11px;
    line-height: 1.25;
    text-align: center;
    color: var(--attr-intensity);
    overflow: hidden;
    flex-shrink: 0;
  }
  .alone {
    max-height: 56px;
    font-size: 11px;
    line-height: 1.25;
    text-align: center;
    padding: 0 3px;
    color: var(--b-muted);
    overflow: hidden auto;
    overflow-wrap: anywhere;
    box-sizing: border-box;
    width: 100%;
  }
  .src {
    height: 28px;
    font-size: 11px;
    line-height: 1.25;
    text-align: center;
    padding: 0 3px;
    overflow: hidden;
    flex-shrink: 0;
    box-sizing: border-box;
  }
  .src.link {
    min-height: 0;
    border: 0;
    background: transparent;
    border-radius: 4px;
    display: block;
    width: 100%;
    white-space: normal;
  }
  .release {
    min-height: 0;
    width: 46px;
    height: 34px;
    padding: 0;
    border-radius: 8px;
    border: 1px solid color-mix(in srgb, var(--kind-hand) 35%, transparent);
    background: color-mix(in srgb, var(--kind-hand) 15%, var(--surface));
    color: var(--kind-hand);
    flex-shrink: 0;
  }
  .spacer {
    height: 34px;
    flex-shrink: 0;
  }
  .addr {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--b-muted);
  }
  .adot {
    width: 6px;
    height: 6px;
    border-radius: 3px;
  }
  .selrow {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: var(--pad);
    min-height: var(--row-h);
  }
  .selrow span {
    width: 5.5rem;
  }
  .selrow input {
    flex: 1;
  }
</style>
