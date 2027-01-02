// What a fixture has (US-897, ADR-0186): its channels as patched, and a
// virtual Intensity where it mixes light from additive colours without an
// Intensity channel. `fixture.channels` holds the patched ones only; what
// works with attributes instead of DMX channels asks here. The server decides
// the same in engine/virtual_intensity.rs.
import type { Attribute } from "../protocol/Attribute";
import type { FixtureState } from "../protocol/FixtureState";

const ADDITIVE: Attribute[] = ["Red", "Green", "Blue", "White", "Amber", "Lime", "UV"];

/** What stands in place of the address of a virtual Intensity. */
// @req FR-1608
export const VIRTUAL = "virtual";

/** Whether the attribute is a colour of light that a virtual Intensity scales. */
// @req FR-1606
export const isAdditive = (attribute: Attribute | null) =>
  attribute !== null && ADDITIVE.includes(attribute);

/** Whether the fixture has an additive colour and no Intensity channel. */
// @req FR-1605
export const hasVirtualIntensity = (fixture: FixtureState) =>
  !fixture.channels.includes("Intensity") && fixture.channels.some(isAdditive);

/** The attributes of the fixture in patch order, a virtual Intensity first. */
// @req FR-1605, FR-1607
export const fixtureAttributes = (fixture: FixtureState): Attribute[] =>
  hasVirtualIntensity(fixture) ? ["Intensity", ...fixture.channels] : fixture.channels;

// @req FR-1607
export const hasAttribute = (fixture: FixtureState, attribute: Attribute) =>
  fixtureAttributes(fixture).includes(attribute);

/** The mixed level of an attribute; a virtual Intensity rests at full. */
// @req FR-1605
export const attributeLevel = (fixture: FixtureState, attribute: Attribute): number =>
  fixture.levels[attribute] ??
  (attribute === "Intensity" && hasVirtualIntensity(fixture) ? 100 : 0);
