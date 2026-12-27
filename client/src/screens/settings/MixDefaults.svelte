<script lang="ts">
  // The mix rule per channel type, kept in the show: channels without a rule
  // of their own follow at once (FR-1037).
  import { CHANNEL_TYPES, MIX_RULES } from "../../lib/flowfixture";
  import type { ChannelRule } from "../../protocol/ChannelRule";
  import type { ClientMessage } from "../../protocol/ClientMessage";
  import type { State } from "../../protocol/State";

  let {
    show,
    send,
    heading = true,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    /** A panel that names itself leaves the heading out. */
    heading?: boolean;
  } = $props();
</script>

<!-- @req FR-1037 -->
<section>
  {#if heading}<h2>Mix defaults</h2>{/if}
  <p class="hint">
    The mix rule of an output channel by its type. Changing a default changes every channel that
    still uses it; a channel with its own rule (set in Signal flow) keeps it.
  </p>
  {#if show.mix_defaults}
    <ul class="list">
      {#each CHANNEL_TYPES as type (type.id)}
        <li>
          <span>{type.name}</span>
          <select
            aria-label={`Default rule for ${type.name}`}
            value={show.mix_defaults[type.key]}
            onchange={(e) =>
              send({
                type: "SetMixDefault",
                channel_type: type.id,
                rule: e.currentTarget.value as ChannelRule,
              })}
          >
            {#each MIX_RULES as r (r.id)}<option value={r.id}>{r.label}</option>{/each}
          </select>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--pad);
  }
</style>
