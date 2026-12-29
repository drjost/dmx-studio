// Which messages are moves of a control (FR-1505): of those, only the newest
// per control and frame period has to reach the server.
import type { ClientMessage } from "../protocol/ClientMessage";

/**
 * What a move moves, the same for every position of it; undefined for every
 * other message, such as a button, a scene recall or a setting.
 */
// @req FR-1505
export function moveKey(message: ClientMessage): string | undefined {
  switch (message.type) {
    case "Set":
    case "SetGroup":
    case "SetByHand":
    case "SetGroupChannelByHand":
    case "SetGrandMaster":
    case "SetSpeedMaster":
    case "SetGroupMaster":
    case "SetControlLevel":
    case "SetChannelValue":
    case "SetEffectRate":
      return JSON.stringify({ ...message, level: 0 });
    case "SetChannel":
    case "SetPaletteColour":
      return JSON.stringify({ ...message, value: 0 });
    case "MoveCrossfader":
      return JSON.stringify({ ...message, position: 0 });
    case "MovePositions":
      return JSON.stringify([message.type, message.positions.map((p) => p.fixture)]);
    case "SetEffectInstance":
      return JSON.stringify([message.type, message.instance.name]);
    case "Batch": {
      const keys = message.messages.map(moveKey);
      return keys.length > 0 && keys.every((k) => k !== undefined)
        ? JSON.stringify(keys)
        : undefined;
    }
    default:
      return undefined;
  }
}
