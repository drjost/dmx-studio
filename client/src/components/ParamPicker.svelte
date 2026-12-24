<script lang="ts">
  // The parameter picker of the Animations screen (FR-483, FR-485; prototype
  // board Devices): a modal tree of the devices of a column with their
  // parameters, search, tabs, tick all and Apply. An animation uses it to
  // choose the parameters it moves, a macro the parameters it sets. It
  // changes nothing until the operator chooses Apply.
  import "../screens/board.css";
  import type { PickDevice } from "../lib/chainboard";

  let {
    title,
    hint,
    devices,
    chosen,
    onapply,
    onclose,
  }: {
    title: string;
    hint: string;
    devices: PickDevice[];
    /** The keys (`device:param`) ticked when the picker opens. */
    chosen: string[];
    onapply: (keys: string[]) => void;
    onclose: () => void;
  } = $props();

  // A working copy; the caller's list changes only on Apply.
  // svelte-ignore state_referenced_locally
  let picked: string[] = $state([...chosen]);
  let query = $state("");
  let tab: "Tree" | "Parameters" = $state("Tree");
  // svelte-ignore state_referenced_locally
  let opened: string[] = $state(
    devices.filter((d) => d.params.some((p) => chosen.includes(p.key))).map((d) => String(d.id)),
  );
  let everything = $state(false);

  const q = $derived(query.trim().toLowerCase());
  const hit = (...xs: string[]) => q === "" || xs.some((x) => x.toLowerCase().includes(q));

  interface Row {
    kind: "device" | "param";
    key: string;
    name: string;
    detail: string;
    meta: string;
    colour: string;
    open?: boolean;
    level: number;
  }

  const rows = $derived.by((): Row[] => {
    const out: Row[] = [];
    for (const d of devices) {
      const self = hit(d.name, d.kind);
      const kids = d.params.filter((p) => hit(p.label, d.name));
      if (!self && kids.length === 0) continue;
      if (tab === "Parameters") {
        for (const p of self && q !== "" ? d.params : kids) {
          out.push({
            kind: "param",
            key: p.key,
            name: `${d.name} · ${p.label}`,
            detail: p.param.toLowerCase(),
            meta: p.meta,
            colour: d.colour,
            level: 1,
          });
        }
        continue;
      }
      const open = everything || opened.includes(String(d.id)) || q !== "";
      const ticked = d.params.filter((p) => picked.includes(p.key)).length;
      out.push({
        kind: "device",
        key: String(d.id),
        name: d.name,
        detail: d.kind,
        meta: ticked > 0 ? `${ticked} ticked` : "",
        colour: d.colour,
        open,
        level: 1,
      });
      if (open) {
        for (const p of self && q !== "" ? d.params : kids) {
          out.push({
            kind: "param",
            key: p.key,
            name: p.label,
            detail: p.param.toLowerCase(),
            meta: p.meta,
            colour: d.colour,
            level: 2,
          });
        }
      }
    }
    return out;
  });
  const shown = $derived(rows.filter((r) => r.kind === "param"));
  const labelOf = (key: string) => {
    for (const d of devices) {
      const p = d.params.find((x) => x.key === key);
      if (p) return `${d.name} · ${p.label}`;
    }
    return key;
  };
  const total = $derived(devices.reduce((n, d) => n + d.params.length, 0));

  function toggle(key: string) {
    picked = picked.includes(key) ? picked.filter((k) => k !== key) : [...picked, key];
  }
  function toggleOpen(key: string) {
    opened = opened.includes(key) ? opened.filter((k) => k !== key) : [...opened, key];
  }
  function key(event: KeyboardEvent) {
    if (event.key === "Escape") onclose();
    else if (event.key === "Enter" && event.ctrlKey) onapply(picked);
  }
</script>

<svelte:window onkeydown={key} />

<div class="board-root veil">
  <div class="backdrop" role="presentation" onclick={onclose}></div>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={title}>
    <div class="top">
      <div class="titles">
        <strong>{title}</strong>
        <span class="hint">{hint}</span>
      </div>
      <button type="button" class="x" aria-label="Close" onclick={onclose}>×</button>
    </div>
    <div class="search">
      <svg
        width="16"
        height="16"
        viewBox="0 0 24 24"
        fill="none"
        stroke="#a0a8b4"
        stroke-width="2"
        aria-hidden="true"
      >
        <circle cx="11" cy="11" r="6"></circle><path d="M20 20l-4.5-4.5"></path>
      </svg>
      <!-- svelte-ignore a11y_autofocus -->
      <input
        aria-label="Search"
        placeholder="Search, e.g. “depth”, “speed”, “strobe”"
        bind:value={query}
        autofocus
      />
      {#if query}
        <button type="button" class="clear" aria-label="Clear search" onclick={() => (query = "")}>
          ×
        </button>
      {/if}
    </div>
    <div class="tabs" role="tablist" aria-label="Show">
      {#each ["Tree", "Parameters"] as const as t (t)}
        <button type="button" role="tab" aria-selected={tab === t} onclick={() => (tab = t)}>
          {t}
          {#if t === "Parameters"}<span class="count">{total}</span>{/if}
        </button>
      {/each}
      <div class="grow"></div>
      {#if tab === "Parameters"}
        <button
          type="button"
          class="tool"
          onclick={() => (picked = [...new Set([...picked, ...shown.map((r) => r.key)])])}
        >
          Tick all {shown.length} shown
        </button>
      {:else}
        <button
          type="button"
          class="tool"
          onclick={() => {
            everything = !everything;
            opened = [];
          }}
        >
          {everything ? "Close all" : "Open all"}
        </button>
      {/if}
    </div>
    <div class="tree" role="tree" aria-multiselectable="true">
      {#if rows.length === 0}
        <div class="none">{q ? `Nothing matches “${query}”.` : "Nothing to choose here."}</div>
      {/if}
      {#each rows as r (`${r.kind}-${r.key}`)}
        <div
          role="treeitem"
          aria-level={r.level}
          aria-selected={r.kind === "param" ? picked.includes(r.key) : false}
          aria-expanded={r.kind === "device" ? r.open : undefined}
          class={["item", { on: r.kind === "param" && picked.includes(r.key) }]}
          style={`padding-left: ${r.kind === "param" && tab === "Tree" ? 32 : 10}px`}
        >
          {#if r.kind === "device"}
            <button
              type="button"
              class="chev"
              aria-label={`${r.open ? "Close" : "Open"} ${r.name}`}
              onclick={() => toggleOpen(r.key)}
            >
              {r.open ? "▾" : "▸"}
            </button>
            <span class="lbl bold">
              <span class="sq" style={`background: ${r.colour}`}></span>
              <span class="nm">{r.name}</span>
              <span class="kind">{r.detail}</span>
              <span class="mono meta">{r.meta}</span>
            </span>
          {:else}
            <span class="chev spacer"></span>
            <label class="lbl">
              <input
                type="checkbox"
                checked={picked.includes(r.key)}
                onchange={() => toggle(r.key)}
              />
              <span class="sq" style={`background: ${r.colour}`}></span>
              <span class="nm">{r.name}</span>
              <span class="kind">{r.detail}</span>
              <span class="mono meta">{r.meta}</span>
            </label>
          {/if}
        </div>
      {/each}
    </div>
    <div class="foot">
      <div class="sum">
        <span class="s1">{picked.length > 0 ? `${picked.length} ticked` : "Nothing ticked"}</span>
        <span class="s2">{picked.map(labelOf).join(", ")}</span>
      </div>
      <button type="button" class="plain" onclick={() => (picked = [])}>Untick all</button>
      <button type="button" class="cancel" onclick={onclose}>Cancel</button>
      <button type="button" class="apply" onclick={() => onapply(picked)}>Apply</button>
    </div>
  </div>
</div>

<style>
  .veil {
    position: fixed;
    inset: 0;
    z-index: 40;
    align-items: center;
    justify-content: center;
    background: transparent;
  }
  .backdrop {
    position: absolute;
    inset: 0;
    background: rgba(6, 8, 11, 0.72);
  }
  .dialog {
    position: relative;
    width: 720px;
    max-width: calc(100vw - 16px);
    height: 660px;
    max-height: calc(100vh - 16px);
    display: flex;
    flex-direction: column;
    border: 1px solid var(--b-line-2);
    border-radius: 14px;
    background: var(--b-panel);
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.5);
  }
  .top {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 14px 16px 10px;
  }
  .titles {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
    min-width: 0;
  }
  .titles strong {
    font-size: 16px;
  }
  .hint {
    font-size: 12px;
    color: var(--b-muted);
  }
  .x {
    min-height: 0;
    width: 36px;
    height: 36px;
    padding: 0;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--b-muted);
    font-size: 20px;
  }
  .search {
    margin: 0 16px 10px;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 42px;
    padding: 0 10px;
    border: 1px solid #4c6a96;
    border-radius: 8px;
    background: var(--b-bg);
  }
  .search input {
    flex: 1;
    height: 38px;
    border: 0;
    outline: none;
    background: transparent;
    color: var(--b-text);
    font-size: 14px;
    padding: 0;
  }
  .clear {
    min-height: 0;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--b-muted);
  }
  .tabs {
    display: flex;
    gap: 6px;
    padding: 0 16px 10px;
    align-items: center;
  }
  .tabs button {
    min-height: 0;
    height: 32px;
    padding: 0 12px;
    border-radius: 8px;
    border: 1px solid var(--b-line-2);
    background: var(--b-card);
    color: var(--b-muted);
    font-size: 12px;
    font-weight: 600;
  }
  .tabs button[aria-selected="true"] {
    background: var(--b-sel);
    color: var(--b-text);
  }
  .tabs .tool {
    color: var(--b-text);
    font-weight: 400;
    padding: 0 10px;
  }
  .count {
    color: var(--b-faint);
  }
  .grow {
    flex: 1;
  }
  .tree {
    flex: 1;
    min-height: 0;
    overflow: auto;
    margin: 0 16px;
    border: 1px solid var(--b-line);
    border-radius: 10px;
    background: var(--b-bg);
    padding: 4px 0;
  }
  .none {
    padding: 24px;
    text-align: center;
    color: var(--b-muted);
    font-size: 13px;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 38px;
    padding-right: 10px;
  }
  .item.on {
    background: #16243a;
  }
  .chev {
    min-height: 0;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--b-muted);
  }
  .chev.spacer {
    display: inline-block;
  }
  .lbl {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 8px;
    height: 100%;
    cursor: pointer;
    font-size: 14px;
  }
  .lbl.bold {
    font-weight: 700;
    cursor: default;
  }
  .lbl input {
    width: 18px;
    height: 18px;
    accent-color: var(--b-blue);
    margin: 0;
    padding: 0;
  }
  .sq {
    width: 8px;
    height: 8px;
    border-radius: 2px;
    flex-shrink: 0;
  }
  .nm {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .kind {
    font-size: 11px;
    color: var(--b-faint);
    white-space: nowrap;
    font-weight: 400;
  }
  .meta {
    margin-left: auto;
    font-size: 11px;
    color: var(--b-muted);
    white-space: nowrap;
    font-weight: 400;
  }
  .foot {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 16px;
  }
  .sum {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .s1 {
    font-size: 13px;
    font-weight: 600;
  }
  .s2 {
    font-size: 11px;
    color: var(--b-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .foot button {
    min-height: 0;
    height: 42px;
    border-radius: 8px;
    border: 1px solid var(--b-line-2);
    font-size: 14px;
    padding: 0 16px;
  }
  .plain {
    background: transparent;
    color: var(--b-muted);
    font-size: 13px;
    padding: 0 14px;
  }
  .cancel {
    background: var(--b-card);
    color: var(--b-text);
  }
  .apply {
    border: 0;
    background: var(--b-blue);
    color: #0b1220;
    font-weight: 700;
    padding: 0 18px;
  }
</style>
