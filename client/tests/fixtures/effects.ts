// Instances of effects for the tests of the client.
import type { EffectChannel } from "../../src/protocol/EffectChannel";
import type { EffectInstance } from "../../src/protocol/EffectInstance";
import type { EffectTarget } from "../../src/protocol/EffectTarget";

/**
 * The targets and channel choices of an instance on `group` whose lanes drive
 * exactly the given channels: attributes on the fixtures of the group, group
 * channels as further targets.
 */
export function driven(
  group: string,
  lanes: Record<string, EffectChannel>,
): Pick<EffectInstance, "targets" | "channels"> {
  const targets: EffectTarget[] = [{ type: "Group", group }];
  const channels: NonNullable<EffectInstance["channels"]> = {};
  for (const [lane, to] of Object.entries(lanes)) {
    if (to.to === "Attribute") {
      channels[lane] = [{ channels: [to] }];
      continue;
    }
    const target: EffectTarget = { type: "GroupChannel", group, channel: to.channel };
    targets.push(target);
    channels[lane] = [{ channels: [] }, { for: target, channels: [to] }];
  }
  return { targets, channels };
}
