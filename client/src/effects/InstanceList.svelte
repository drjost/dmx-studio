<script lang="ts">
  // The effects screen of a tablet or computer (FR-981): the effects tree,
  // then one row per instance or the editor of a definition, then the groups
  // and fixtures (ADR-0137).
  import { tick, untrack } from "svelte";
  import ViewBar from "../components/ViewBar.svelte";
  import {
    keepSearch,
    panelOpen,
    searchText,
    storedTab,
    storePanel,
    storeTab,
  } from "../lib/viewbar";
  import Panel from "../screens/Panel.svelte";
  import {
    addTarget,
    definitionOf,
    instancesIn,
    treeNodes,
    usesTarget,
    type LiveLevels,
    type TreeNode,
  } from "../lib/effectscreen";
  import { MAX_STEPS, STEPS, addStep, newInstance, targetsText } from "../lib/effects";
  import type { StepKind } from "../protocol/StepKind";
  import { valueWatch } from "../lib/valuewatch";
  import type { EffectDefinition } from "../protocol/EffectDefinition";
  import type { EffectTarget } from "../protocol/EffectTarget";
  import type { ValuesQuery } from "../protocol/ValuesQuery";
  import type { ValuesReport } from "../protocol/ValuesReport";
  import type { ScreenContext } from "../screens/context";
  import Definitions from "./Definitions.svelte";
  import EffectsTree, { type Selection } from "./EffectsTree.svelte";
  import InstanceRow from "./InstanceRow.svelte";
  import StepLibrary from "./StepLibrary.svelte";
  import type { Popup, RowDrag } from "./popup";
  import { messages } from "../lib/messages.svelte";

  let {
    ctx,
  }: {
    ctx: ScreenContext;
  } = $props();

  const show = $derived(ctx.show);
  const instances = $derived(instancesIn(show));
  const definitions = $derived(show.effects?.definitions ?? []);
  const nodes = $derived(treeNodes(show));

  // @req FR-1083
  let find = $state(searchText("Effects"));
  function search(value: string) {
    find = value;
    keepSearch("Effects", value);
  }

  // @req FR-987, FR-1087, FR-1291, FR-1301
  const side = $derived(ctx.panels === "side");
  let beside = $state({
    left: panelOpen("Effects", "left", true),
    right: panelOpen("Effects", "right", true),
  });
  let drawer: "left" | "right" | "steps" | undefined = $state();
  const treeShown = $derived(side ? beside.left : drawer === "left");
  function showPanel(edge: "left" | "right", shown: boolean) {
    if (side) {
      beside = { ...beside, [edge]: shown };
      storePanel("Effects", edge, shown);
    } else drawer = shown ? edge : undefined;
  }
  let filter: TreeNode | undefined = $state();
  let open: { name: string; popup: Popup } | undefined = $state();
  let folds: Record<string, Record<string, boolean>> = $state({});
  let drag: RowDrag = $state();
  let picking: { target?: EffectTarget | undefined } | undefined = $state();
  /** Whether the step library stands beside the editor; not stored. */
  let stepLibrary = $state(false);

  // ---- what the main area shows (FR-1297 to FR-1299)
  // @req FR-1299
  function restore(): Selection {
    try {
      const kept = JSON.parse(storedTab("Effects") ?? "") as Selection;
      if (kept.kind === "definition" || kept.kind === "instance") return kept;
    } catch {
      // Nothing kept yet.
    }
    return { kind: "all" };
  }
  let selection: Selection = $state(restore());
  $effect(() => storeTab("Effects", JSON.stringify(selection)));
  /** What the tree marks: what was chosen, as far as the show still has it. */
  const marked = $derived.by((): Selection => {
    const chosen = selection;
    if (chosen.kind === "all") return chosen;
    const name = chosen.kind === "definition" ? chosen.name : chosen.definition;
    if (definitions.some((d) => d.name === name)) return chosen;
    if (chosen.kind === "instance") return { kind: "all" };
    return { kind: "definition", name: definitions[0]?.name ?? "" };
  });
  const editing = $derived(marked.kind === "definition" ? marked.name : undefined);
  const editingDefinition = $derived(definitions.find((d) => d.name === editing));
  const chosen = $derived(marked.kind === "instance" ? marked.name : undefined);

  // ---- the right panel: the step library in place of Groups and fixtures
  // @req FR-1629
  const libraryShown = $derived(editing !== undefined && (side ? stepLibrary : drawer === "steps"));
  const listShown = $derived(!libraryShown && (side ? beside.right : drawer === "right"));
  function toggleLibrary() {
    if (side) stepLibrary = !stepLibrary;
    else drawer = libraryShown ? undefined : "steps";
  }

  /** Definitions sent with an added step and not answered yet; "+" builds on the last. */
  let unanswered: EffectDefinition[] = $state.raw([]);
  const latest = $derived(unanswered.at(-1) ?? editingDefinition);
  const full = $derived((latest?.steps?.length ?? 0) >= MAX_STEPS);
  // @req FR-1615, FR-1629
  function addLibraryStep(kind: StepKind) {
    if (!latest || full) return;
    const definition = addStep(latest, kind);
    unanswered = [...unanswered, definition];
    ctx.send({ type: "SetEffectDefinition", definition });
    messages.confirm(`Step “${STEPS[kind].title}” added.`);
  }
  // The server's definition counts again once it holds the last step sent, or
  // when something else changed it.
  const stepsOf = (d: EffectDefinition | undefined) =>
    JSON.stringify([d?.name, (d?.steps ?? []).map((s) => [s.id, s.kind])]);
  const answer = $derived(JSON.stringify(editingDefinition));
  $effect(() => {
    void answer;
    untrack(() => {
      const place = unanswered.findIndex((d) => stepsOf(d) === stepsOf(editingDefinition));
      unanswered = place < 0 ? [] : unanswered.slice(place + 1);
    });
  });
  // A refusal or a lost connection may have dropped any of them.
  const error = $derived(ctx.lastError);
  const connected = $derived(ctx.connected);
  $effect(() => {
    void [error, connected];
    unanswered = [];
  });

  // The mark stays on a renamed instance.
  // @req FR-1298
  let known: string[] = [];
  $effect(() => {
    const names = instances.map((i) => i.name);
    untrack(() => {
      const now = selection;
      if (now.kind === "instance" && known.includes(now.name) && !names.includes(now.name)) {
        const fresh = instances.filter(
          (i) => i.definition === now.definition && !known.includes(i.name),
        );
        if (fresh.length === 1) selection = { ...now, name: fresh[0]!.name };
      }
      known = names;
    });
  });

  /** What the operator chooses; a definition still on its way no longer opens. */
  function choose(next: Selection) {
    editor?.stay();
    go(next);
  }
  function go(next: Selection) {
    selection = next;
    if (next.kind !== "definition") stepLibrary = false;
    open = undefined;
    picking = undefined;
    if (next.kind !== "definition" || drawer !== "steps") drawer = undefined;
    if (next.kind === "instance") filter = undefined;
  }
  function moved(from: string, to: string | null) {
    const now = selection;
    if (now.kind === "definition" && now.name === from) {
      selection = { kind: "definition", name: to ?? "" };
    } else if (now.kind === "instance" && now.definition === from && to !== null) {
      selection = { ...now, definition: to };
    }
    if (folded[from] !== undefined && to !== null) folded = { ...folded, [to]: folded[from] };
  }
  /** "Where used" of the editor selects the instance in the tree. */
  function openInstance(name: string, panel: "menu" | "targets") {
    const definition =
      instances.find((i) => i.name === name)?.definition ??
      (definitions.find((d) => d.name === editing) ?? definitions[0])?.name ??
      "";
    search("");
    choose({ kind: "instance", name, definition });
    filter = undefined;
    folded = { ...folded, [definition]: false };
    open = { name, popup: { kind: panel } };
  }

  // The newest first; a row with an open panel stays whatever is searched.
  // @req FR-1302
  const matching = $derived(
    [...instances].reverse().filter((i) => {
      const text = find.trim().toLowerCase();
      return (
        open?.name === i.name ||
        ((!filter || usesTarget(show, i, filter.target)) &&
          (i.name.toLowerCase().includes(text) ||
            targetsText(show, i).toLowerCase().includes(text)))
      );
    }),
  );
  // @req FR-1298, FR-1299
  const rows = $derived.by(() => {
    const now = marked;
    if (now.kind === "definition") return [];
    return now.kind === "instance"
      ? matching.filter((i) => i.definition === now.definition)
      : matching;
  });
  const count = $derived(editing === undefined ? rows.length : matching.length);
  const heading = $derived(
    filter ? `${count} on ${filter.label}` : `${count} of ${instances.length} in this project`,
  );

  // @req FR-1298
  let inner: HTMLElement | undefined = $state();
  const scrollTo = $derived(rows.some((i) => i.name === chosen) ? chosen : undefined);
  $effect(() => {
    if (!scrollTo) return;
    void tick().then(() =>
      inner?.querySelector('[aria-current="true"]')?.scrollIntoView?.({ block: "nearest" }),
    );
  });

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

  // ---- the tree (FR-1291)
  let folded: Record<string, boolean> = $state({});
  let editor: ReturnType<typeof Definitions> | undefined = $state();

  // ---- + Effect (FR-986) and "+" on an effect node (FR-1294)
  function create(definition: EffectDefinition, node = false) {
    const made = newInstance(show, definition, node ? undefined : picking?.target);
    ctx.send({ type: "SetEffectInstance", instance: made });
    search("");
    // "+ Effect" leaves All instances as it is.
    choose(
      !node && selection.kind === "all"
        ? selection
        : { kind: "instance", name: made.name, definition: definition.name },
    );
    filter = undefined;
    folded = { ...folded, [definition.name]: false };
    open = { name: made.name, popup: { kind: "targets" } };
  }

  /** Opens the choice of definitions; without one the bar says what to do. */
  // @req FR-1473, FR-1613
  function pick(next: typeof picking) {
    if (next && definitions.length === 0) {
      messages.hint("No definition yet. Make one with “+ New definition”.");
      return;
    }
    picking = next;
  }

  function outside(event: PointerEvent) {
    const target = event.target as Element;
    if (target.closest(".pop, [aria-expanded], .picker, .shade")) return;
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
  <nav class="groups" aria-label="Groups and fixtures">
    <div class="lb">Groups and fixtures</div>
    <p>Drag one onto an effect to apply it. Press to show only its effects.</p>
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
          // Its effects are rows, which the editor does not show.
          if (selection.kind !== "all") {
            editor?.stay();
            selection = { kind: "all" };
          }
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

{#snippet libraryPanel()}
  <!-- @req FR-1629 -->
  <StepLibrary add={addLibraryStep} {full} />
{/snippet}

{#snippet status()}
  <span title={heading}>{heading}</span>
{/snippet}

{#snippet newDefinition()}
  <!-- @req FR-1627, FR-1628 -->
  <button type="button" class="vb-btn" onclick={() => editor?.newEffect()}>
    + New definition
  </button>
{/snippet}

<!-- @req FR-986 -->
{#snippet newEffect()}
  <div
    class="picker"
    role="presentation"
    ondragover={(e) => dragged && e.preventDefault()}
    ondrop={(e) => {
      e.preventDefault();
      pick({ target: dragged?.target });
      drag = undefined;
    }}
  >
    <button
      type="button"
      class="vb-btn vb-primary new"
      aria-expanded={picking !== undefined}
      onclick={() => {
        open = undefined;
        pick(picking ? undefined : {});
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
        {/each}
      </div>
    {/if}
  </div>
{/snippet}

{#snippet tree()}
  <EffectsTree
    {ctx}
    selection={marked}
    {find}
    {folded}
    onFold={(name, now) => (folded = { ...folded, [name]: now })}
    onSelect={choose}
    onNew={(name) => {
      const definition = definitions.find((d) => d.name === name);
      if (definition) create(definition, true);
    }}
    onAction={(action, name) => editor?.run(action, name)}
    onCopyLibrary={(name) => editor?.copy(name)}
    onDeleteLibrary={(name) => editor?.removeFromLibrary(name)}
  />
{/snippet}

<!-- @req FR-1090, FR-1627 -->
<ViewBar
  label="Effects"
  left={{
    label: "Effects",
    pressed: treeShown,
    onToggle: () => showPanel("left", !treeShown),
  }}
  afterLeft={newDefinition}
  search={{ label: "Filter effects", placeholder: "Filter effects", value: find, oninput: search }}
  {status}
  actions={[{ label: "Stop all effects", run: () => ctx.send({ type: "StopAllEffects" }) }]}
  primary={newEffect}
  right={[
    ...(editing !== undefined
      ? [
          {
            label: "Step library",
            pressed: libraryShown,
            onToggle: toggleLibrary,
          },
        ]
      : []),
    {
      label: "Groups and fixtures",
      pressed: listShown,
      onToggle: () => {
        const shown = !listShown;
        stepLibrary = false;
        showPanel("right", shown);
      },
    },
  ]}
/>

<div class={["list", { dragging: drag !== undefined }]}>
  {#if treeShown}
    {#if side}
      {@render tree()}
    {:else}
      <Panel title="Effects" mode={ctx.panels} edge="left" onclose={() => (drawer = undefined)}>
        {@render tree()}
      </Panel>
    {/if}
  {/if}

  <section class="main">
    <Definitions
      bind:this={editor}
      {ctx}
      shown={editing}
      {openInstance}
      {moved}
      select={(name, added) => {
        // @req FR-1626, FR-1628: a search does not hide the added definition.
        if (added && !name.toLowerCase().includes(find.trim().toLowerCase())) search("");
        go({ kind: "definition", name });
      }}
    />
    {#if editing === undefined}
      <div class="scroll">
        <div class="inner" bind:this={inner}>
          <div class="columns" aria-hidden="true">
            <span class="io"><span>Source</span><span>Input</span></span>
            <span class="center">Effect</span>
            <span>Output lane × fixture, in order</span>
          </div>
          {#each rows as instance (instance.name)}
            <div
              class={["slot", { chosen: instance.name === chosen }]}
              aria-current={instance.name === chosen ? "true" : undefined}
            >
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
            </div>
          {:else}
            <p class="empty">
              {instances.length
                ? "No effect here."
                : "No effect yet. “+ Effect” makes one from a definition."}
            </p>
          {/each}
        </div>
      </div>
    {/if}
  </section>

  {#if listShown || libraryShown}
    {#if side}
      {#if libraryShown}{@render libraryPanel()}{:else}{@render targets()}{/if}
    {:else}
      <Panel
        title={libraryShown ? "Step library" : "Groups and fixtures"}
        mode={ctx.panels}
        onclose={() => (drawer = undefined)}
      >
        {#if libraryShown}{@render libraryPanel()}{:else}{@render targets()}{/if}
      </Panel>
    {/if}
  {/if}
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
  .groups {
    flex: 0 0 200px;
    box-sizing: border-box;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 12px 10px 24px;
    border-left: 1px solid var(--line);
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
  .groups p {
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
    min-height: 0;
    flex: 1;
    border: 0;
    padding: 0;
  }
  :global(.list .sheet) .lb {
    display: none;
  }
  :global(.list .sheet) .groups p {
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
    box-shadow: 0 10px 28px var(--shadow);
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
  .slot.chosen > :global(.row) {
    box-shadow: inset 0 0 0 1px var(--accent);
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
    .groups {
      flex-basis: 156px;
    }
    .groups p {
      display: none;
    }
  }
</style>
