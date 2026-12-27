<script lang="ts">
  // The effects screen of a tablet or computer (FR-981): the groups and
  // fixtures, then one row per instance.
  import { untrack, type Snippet } from "svelte";
  import ViewBar, { type ViewTabs } from "../components/ViewBar.svelte";
  import { keepSearch, panelOpen, searchText, storePanel } from "../lib/viewbar";
  import Panel from "../screens/Panel.svelte";
  import RunningChips from "./RunningChips.svelte";
  import {
    addTarget,
    definitionOf,
    instancesIn,
    treeNodes,
    usesTarget,
    type LiveLevels,
    type TreeNode,
  } from "../lib/effectscreen";
  import { newInstance, runningInstances, targetsText } from "../lib/effects";
  import { valueWatch } from "../lib/valuewatch";
  import type { EffectDefinition } from "../protocol/EffectDefinition";
  import type { EffectTarget } from "../protocol/EffectTarget";
  import type { ValuesQuery } from "../protocol/ValuesQuery";
  import type { ValuesReport } from "../protocol/ValuesReport";
  import type { ScreenContext } from "../screens/context";
  import InstanceRow from "./InstanceRow.svelte";
  import type { Popup, RowDrag } from "./popup";

  let {
    ctx,
    focus,
    focused,
    tabs,
    warnings,
  }: {
    ctx: ScreenContext;
    /** A panel to open when the list is shown, e.g. from the definitions. */
    focus?: { name: string; popup: Popup } | undefined;
    /** Told when `focus` was taken. */
    focused?: () => void;
    /** The sub-views of Effects, for the view bar. */
    tabs?: ViewTabs;
    /** The warnings below the view bar. */
    warnings?: Snippet;
  } = $props();

  const show = $derived(ctx.show);
  const instances = $derived(instancesIn(show));
  const definitions = $derived(show.effects?.definitions ?? []);
  const running = $derived(runningInstances(show));
  const nodes = $derived(treeNodes(show));

  // @req FR-1083
  let find = $state(searchText("Effects"));
  function search(value: string) {
    find = value;
    keepSearch("Effects", value);
  }

  // @req FR-987, FR-1087
  const side = $derived(ctx.panels === "side");
  let beside = $state(panelOpen("Effects", "left", true));
  let drawer = $state(false);
  const listShown = $derived(side ? beside : drawer);
  function showList(shown: boolean) {
    if (side) {
      beside = shown;
      storePanel("Effects", "left", shown);
    } else drawer = shown;
  }
  let filter: TreeNode | undefined = $state();
  let open: { name: string; popup: Popup } | undefined = $state();
  let folds: Record<string, Record<string, boolean>> = $state({});
  let drag: RowDrag = $state();
  let picking: { target?: EffectTarget | undefined } | undefined = $state();

  $effect(() => {
    const next = focus;
    if (!next) return;
    untrack(() => {
      open = next;
      filter = undefined;
      search("");
      focused?.();
    });
  });

  // The newest first; a row with an open panel stays whatever is searched.
  const rows = $derived(
    [...instances]
      .reverse()
      .filter(
        (i) =>
          open?.name === i.name ||
          ((!filter || usesTarget(show, i, filter.target)) &&
            `${i.name} ${i.definition} ${targetsText(show, i)}`
              .toLowerCase()
              .includes(find.trim().toLowerCase())),
      ),
  );
  const heading = $derived(
    filter
      ? `${rows.length} on ${filter.label}`
      : `${rows.length} of ${instances.length} in this show`,
  );

  // ---- live levels of inputs fed by effects and group channels (FR-983)
  let report = $state.raw<ValuesReport>();
  const wanted = $derived.by(() => {
    const connections = instances.flatMap((i) => Object.values(i.inputs ?? {}));
    const query: ValuesQuery = {
      outputs: connections.flatMap((c) =>
        c?.from === "Output" ? [{ instance: c.instance, output: c.output }] : [],
      ),
      group_channels: connections.flatMap((c) =>
        c?.from === "GroupChannel" ? [{ group: c.group, channel: c.channel }] : [],
      ),
    };
    return JSON.stringify(query);
  });
  $effect(() => valueWatch.listen((r) => (report = r)));
  $effect(() => valueWatch.need(ctx.send, JSON.parse(wanted) as ValuesQuery));
  const live = $derived<LiveLevels>({
    outputs: Object.fromEntries(
      (report?.outputs ?? []).map((o) => [`${o.instance}:${o.output}`, o.level]),
    ),
    groups: Object.fromEntries(
      (report?.group_channels ?? []).map((g) => [`${g.group}:${g.channel}`, g.output / 2.55]),
    ),
  });

  // ---- + Effect (FR-986)
  function create(definition: EffectDefinition) {
    const made = newInstance(show, definition, picking?.target);
    ctx.send({ type: "SetEffectInstance", instance: made });
    picking = undefined;
    search("");
    filter = undefined;
    open = { name: made.name, popup: { kind: "targets" } };
  }

  function outside(event: PointerEvent) {
    const target = event.target as Element;
    if (target.closest(".pop, [aria-expanded], .picker")) return;
    open = undefined;
    picking = undefined;
  }
  function escape(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    open = undefined;
    picking = undefined;
  }
  const dragged = $derived(drag?.kind === "target" ? drag : undefined);
</script>

<svelte:window onpointerdown={outside} onkeydown={escape} />

{#snippet targets()}
  <!-- @req FR-987 -->
  <nav aria-label="Groups and fixtures">
    <div class="lb">Groups and fixtures</div>
    <p>Drag one onto an effect to apply it. Click to show only its effects.</p>
    <!-- A fixture stands under each of its groups: the key has the place in the list. -->
    {#each nodes as node, place (`${place}:${node.key}`)}
      <button
        type="button"
        class={["node", { child: node.depth === 1, on: filter?.key === node.key }]}
        aria-pressed={filter?.key === node.key}
        draggable="true"
        ondragstart={(e) => {
          e.dataTransfer?.setData("text/plain", node.label);
          drag = { kind: "target", target: node.target, label: node.label };
          open = undefined;
          picking = undefined;
        }}
        ondragend={() => (drag = undefined)}
        onclick={() => {
          filter = filter?.key === node.key ? undefined : node;
          open = undefined;
        }}
      >
        <span class="grow">{node.label}</span>
        <span class="count">{node.count || ""}</span>
      </button>
    {:else}
      <p>No fixtures yet. Add them in Setup.</p>
    {/each}
  </nav>
{/snippet}

{#snippet status()}
  <span>{heading}</span>
  <!-- @req FR-991 -->
  <RunningChips {running} stop={(name) => ctx.send({ type: "StopEffect", name })} />
{/snippet}

<!-- @req FR-986 -->
{#snippet newEffect()}
  <div
    class="picker"
    role="presentation"
    ondragover={(e) => dragged && e.preventDefault()}
    ondrop={(e) => {
      e.preventDefault();
      picking = { target: dragged?.target };
      drag = undefined;
    }}
  >
    <button
      type="button"
      class="vb-btn vb-primary new"
      aria-expanded={picking !== undefined}
      onclick={() => {
        open = undefined;
        picking = picking ? undefined : {};
      }}
    >
      {dragged ? `+ New effect on ${dragged.label}` : "+ Effect"}
    </button>
    {#if picking}
      <div class="types" role="menu" aria-label="Definitions">
        {#each definitions as d (d.name)}
          <button type="button" class="type" role="menuitem" onclick={() => create(d)}>
            <b>{d.name}</b>
            <span>{d.outputs.map((o) => o.name).join(", ") || "no output yet"}</span>
          </button>
        {:else}
          <p>No definition yet. Make one under Definitions.</p>
        {/each}
      </div>
    {/if}
  </div>
{/snippet}

<!-- @req FR-1090, FR-1099 -->
<ViewBar
  label="Effects"
  left={{
    label: "Groups and fixtures",
    pressed: listShown,
    onToggle: () => showList(!listShown),
  }}
  {tabs}
  search={{ label: "Find an effect", placeholder: "Find an effect", value: find, oninput: search }}
  {status}
  stretch
  actions={[{ label: "Stop all effects", run: () => ctx.send({ type: "StopAllEffects" }) }]}
  primary={newEffect}
/>
{@render warnings?.()}

<div class={["list", { dragging: drag !== undefined }]}>
  {#if listShown}
    {#if side}
      {@render targets()}
    {:else}
      <Panel
        title="Groups and fixtures"
        mode={ctx.panels}
        edge="left"
        onclose={() => (drawer = false)}
      >
        {@render targets()}
      </Panel>
    {/if}
  {/if}

  <section class="main">
    <div class="scroll">
      <div class="inner">
        <div class="columns" aria-hidden="true">
          <span class="io"><span>Source</span><span>Input</span></span>
          <span class="center">Effect</span>
          <span>Output lane × fixture, in order</span>
        </div>
        {#each rows as instance (instance.name)}
          <InstanceRow
            {ctx}
            {instance}
            {live}
            popup={open?.name === instance.name ? open.popup : undefined}
            setPopup={(popup) => {
              picking = undefined;
              open = popup ? { name: instance.name, popup } : undefined;
            }}
            folds={folds[instance.name] ?? {}}
            setFolds={(next) => (folds = { ...folds, [instance.name]: next })}
            {drag}
            setDrag={(next) => (drag = next)}
            onDropTarget={() => {
              if (dragged && definitionOf(show, instance)) {
                for (const m of addTarget(show, instance, dragged.target)) ctx.send(m);
              }
              drag = undefined;
            }}
          />
        {:else}
          <p class="empty">
            {instances.length
              ? "No effect here."
              : "No effect yet. “+ Effect” makes one from a definition."}
          </p>
        {/each}
      </div>
    </div>
  </section>
</div>

<style>
  .list {
    --ins: 290px;
    --mid: 230px;
    --col: 78px;
    display: flex;
    flex: 1;
    min-height: 0;
  }
  button {
    min-height: 0;
  }
  nav {
    flex: 0 0 200px;
    box-sizing: border-box;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 12px 10px 24px;
    border-right: 1px solid var(--line);
    background: var(--surface);
  }
  .lb,
  .columns {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .lb {
    padding: 0 8px 4px;
  }
  nav p {
    margin: 0;
    padding: 0 8px 8px;
    font-size: 12px;
    line-height: 1.4;
    color: var(--muted);
  }
  .node {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 8px;
    width: 100%;
    min-height: 30px;
    padding: 3px 8px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    font-size: 13px;
    font-weight: 600;
    text-align: left;
    cursor: grab;
  }
  .node.child {
    padding-left: 22px;
    font-weight: 400;
  }
  .node:hover {
    background: var(--line);
  }
  .node.on {
    background: var(--accent-bg);
    border-color: var(--accent-line);
  }
  .grow {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    font-size: 12px;
    font-weight: 400;
    color: var(--muted);
  }
  /* A drag out of the drawer reaches the rows and "+ Effect". */
  .list.dragging :global(.backdrop) {
    pointer-events: none;
  }
  :global(.list .sheet) nav {
    flex: 1;
    border: 0;
    padding: 0;
  }
  :global(.list .sheet) .lb {
    display: none;
  }
  :global(.list .sheet) nav p {
    display: block;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .picker {
    position: relative;
  }
  .types {
    position: absolute;
    top: calc(100% + 4px);
    right: 0;
    z-index: 30;
    width: 260px;
    max-height: 440px;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px;
    border: 1px solid var(--accent);
    border-radius: 10px;
    background: var(--surface-3);
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.6);
  }
  .type {
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    min-height: 44px;
    padding: 4px 8px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    font-size: 13px;
    text-align: left;
  }
  .type:hover {
    background: var(--line);
  }
  .type span {
    font-size: 12px;
    color: var(--muted);
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
  /* Room below the last row for its panels. */
  .inner {
    min-width: calc(var(--ins) + var(--mid) + 260px);
    padding-bottom: 460px;
  }
  .columns {
    position: sticky;
    top: 0;
    z-index: 10;
    display: grid;
    grid-template-columns: var(--ins) var(--mid) minmax(0, 1fr);
    gap: 14px;
    padding: 8px 16px;
    border-bottom: 1px solid var(--line);
    background: var(--surface);
  }
  .io {
    display: flex;
    justify-content: space-between;
    padding: 0 8px;
  }
  .center {
    text-align: center;
  }
  .empty {
    margin: 0;
    padding: 24px 16px;
    color: var(--muted);
  }
  /* A tablet held sideways, 1024 px wide: narrower columns, more matrix. */
  @media (max-width: 1279px) {
    .list {
      --ins: 228px;
      --mid: 180px;
      --col: 66px;
    }
    nav {
      flex-basis: 156px;
    }
    nav p {
      display: none;
    }
  }
</style>
