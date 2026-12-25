#!/usr/bin/env python3
"""Build the built-in fixture library `server/library/builtin.json.gz`.

ADR-0046: the server embeds a compressed JSON list of fixture types in the
internal model (ADR-0043, ADR-0044). This script writes that file. It uses
the Python standard library only and never downloads anything: the release
manager checks out the sources below at the pinned tags first and passes
their folders.

    # seed library (generic types only; what the repository carries
    # between releases)
    python tools/build_library.py --seed

    # release build (Q-121)
    git clone --depth 1 --branch <tag> https://github.com/OpenLightingProject/open-fixture-library ofl
    git clone --depth 1 --branch <tag> https://github.com/mcallegari/qlcplus qlcplus
    python tools/build_library.py --ofl ofl --ofl-tag <tag> \
        --qlc qlcplus/resources/fixtures --qlc-tag <tag>

Pin the tags in SOURCES before the release build and commit the generated
file with the release, so that builds need no network.

A channel whose function has no attribute in the engine yet is left out
with its fixture; the script prints how many fixtures it left out, so the
mapping tables below can grow with the attribute model.
"""

from __future__ import annotations

import argparse
import gzip
import json
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "server" / "library" / "builtin.json.gz"
# NFR-031: the built-in library adds at most 50 MB to the installed server.
MAX_BYTES = 50 * 1024 * 1024

# The sources of the built-in library. `tag` is pinned at release time.
SOURCES = {
    "ofl": {
        "library": "Open Fixture Library",
        "repository": "https://github.com/OpenLightingProject/open-fixture-library",
        "licence": "MIT",
        "tag": None,
    },
    "qlc": {
        "library": "QLC+",
        "repository": "https://github.com/mcallegari/qlcplus",
        "licence": "Apache-2.0",
        "tag": None,
    },
}

# Generic types that the repository carries between releases, so that the
# mechanism and its tests work without the sources.
SEED_SOURCE = {"kind": "Builtin", "library": "dmx-studio", "licence": "MIT"}


def detail(default: int = 0, fine_of: int | None = None, ranges=()) -> dict:
    return {
        "default": default,
        "fine_of": fine_of,
        "ranges": [{"name": n, "low": lo, "high": hi} for n, lo, hi in ranges],
    }


def mode(name: str, channels: list[str], details: list[dict] | None = None) -> dict:
    return {"name": name, "channels": channels, "details": details or []}


def seed() -> list[dict]:
    def generic(name: str, version, modes: list[dict]) -> dict:
        return {
            "manufacturer": "Generic",
            "name": name,
            "version": version,
            "modes": modes,
            "source": SEED_SOURCE,
            "changed": False,
        }

    gobos = [("open", 0, 9), ("gobo 1", 10, 19), ("gobo 2", 20, 29), ("spin", 128, 255)]
    return [
        generic(
            "LED PAR RGBW",
            None,
            [
                mode("4ch", ["Red", "Green", "Blue", "White"]),
                mode("5ch", ["Intensity", "Red", "Green", "Blue", "White"]),
            ],
        ),
        generic(
            "Dimmer 16 bit",
            None,
            [mode("2ch", ["Intensity", "Intensity"], [detail(), detail(fine_of=0)])],
        ),
        generic(
            "Spot with gobo wheel",
            "v1",
            [
                mode(
                    "6ch",
                    ["Intensity", "Red", "Green", "Blue", "Gobo", "Focus"],
                    [detail(), detail(), detail(), detail(), detail(ranges=gobos), detail(128)],
                )
            ],
        ),
        generic(
            "Spot with gobo wheel",
            "v2",
            [
                mode(
                    "8ch",
                    ["Intensity", "Intensity", "Red", "Green", "Blue", "Gobo", "Focus", "Zoom"],
                    [
                        detail(),
                        detail(fine_of=0),
                        detail(),
                        detail(),
                        detail(),
                        detail(ranges=gobos),
                        detail(128),
                        detail(128),
                    ],
                )
            ],
        ),
        generic(
            "Wash zoom",
            None,
            [mode("6ch", ["Intensity", "Red", "Green", "Blue", "White", "Zoom"])],
        ),
    ]


# --- Open Fixture Library (JSON) ---

# Kept in step with ofl_attribute in server/src/import.rs where it is simple
# (FR-701 to FR-707, FR-709); gobo rotation needs the wheel and is left out.
OFL_COLOURS = {
    c: c for c in ("Red", "Green", "Blue", "White", "Amber", "Lime", "UV", "Cyan", "Magenta", "Yellow")
}
OFL_TYPES = {
    "Intensity": "Intensity",
    "Zoom": "Zoom",
    "Focus": "Focus",
    "Iris": "Iris",
    "WheelSlot": "Gobo",
    "ShutterStrobe": "Shutter",
    "ColorTemperature": "ColorTemperature",
    "Frost": "Frost",
    "PrismRotation": "PrismRotation",
}


def ofl_attribute(capability: dict) -> str | None:
    kind = capability.get("type")
    if kind == "ColorIntensity":
        return OFL_COLOURS.get(capability.get("color", ""))
    if kind == "WheelSlot" and "gobo" not in str(capability.get("wheel", "gobo")).lower():
        return None
    return OFL_TYPES.get(kind)


def ofl_value(value, fine: bool = False) -> int:
    if isinstance(value, str) and value.endswith("%"):
        return round(float(value[:-1]) / 100 * 255)
    return int(value or 0) >> (8 if fine else 0)


def ofl_channel(name: str, channel: dict) -> tuple[str, dict] | None:
    capabilities = channel.get("capabilities") or [channel.get("capability", {})]
    attributes = {ofl_attribute(c) for c in capabilities} - {None}
    if len(attributes) != 1:
        return None
    ranges = [
        (c.get("comment") or c.get("slotNumber") or c.get("type"), *c["dmxRange"])
        for c in capabilities
        if "dmxRange" in c and len(capabilities) > 1
    ]
    ranges = [(str(n), int(lo), int(hi)) for n, lo, hi in ranges]
    return attributes.pop(), detail(ofl_value(channel.get("defaultValue", 0)), ranges=ranges)


def ofl(folder: Path) -> tuple[list[dict], int]:
    manufacturers = json.loads((folder / "fixtures" / "manufacturers.json").read_text("utf-8"))
    source = {"kind": "Builtin", "library": SOURCES["ofl"]["library"], "licence": SOURCES["ofl"]["licence"]}
    types, skipped = [], 0
    for path in sorted((folder / "fixtures").glob("*/*.json")):
        data = json.loads(path.read_text("utf-8"))
        maker = manufacturers.get(path.parent.name, {}).get("name", path.parent.name)
        channels: dict[str, tuple[str, dict]] = {}
        for name, channel in data.get("availableChannels", {}).items():
            mapped = ofl_channel(name, channel)
            if mapped:
                channels[name] = mapped
                for alias in channel.get("fineChannelAliases", []):
                    channels[alias] = (mapped[0], {"fine_of": name})
        modes = []
        for m in data.get("modes", []):
            names = m.get("channels", [])
            if not names or not all(isinstance(n, str) and n in channels for n in names):
                modes = []
                break
            attrs = [channels[n][0] for n in names]
            details = []
            for n in names:
                d = channels[n][1]
                if "fine_of" in d and set(d) == {"fine_of"}:
                    coarse = d["fine_of"]
                    d = detail(fine_of=names.index(coarse) if coarse in names else None)
                details.append(d)
            modes.append(mode(m.get("name", m.get("shortName", "")), attrs, details))
        if not modes:
            skipped += 1
            continue
        types.append(
            {
                "manufacturer": maker,
                "name": data["name"],
                "version": None,
                "modes": modes,
                "source": source,
                "changed": False,
            }
        )
    return types, skipped


# --- QLC+ (.qxf, XML) ---

QLC_NS = "{http://www.qlcplus.org/FixtureDefinition}"
QLC_PRESETS = {
    "IntensityDimmer": "Intensity",
    "IntensityMasterDimmer": "Intensity",
    "IntensityRed": "Red",
    "IntensityGreen": "Green",
    "IntensityBlue": "Blue",
    "IntensityWhite": "White",
    "BeamZoomSmallBig": "Zoom",
    "BeamZoomBigSmall": "Zoom",
    "BeamFocusNearFar": "Focus",
    "BeamFocusFarNear": "Focus",
    "GoboWheel": "Gobo",
}
QLC_FINE_PRESETS = {"IntensityDimmerFine": "Intensity", "IntensityMasterDimmerFine": "Intensity"}
QLC_GROUPS = {"Intensity": "Intensity", "Gobo": "Gobo"}
QLC_COLOURS = {"Red": "Red", "Green": "Green", "Blue": "Blue", "White": "White"}


def qlc_channel(channel: ET.Element) -> tuple[str, dict] | None:
    preset = channel.get("Preset")
    if preset in QLC_PRESETS:
        attribute = QLC_PRESETS[preset]
    elif preset in QLC_FINE_PRESETS:
        return QLC_FINE_PRESETS[preset], {"fine": True}
    else:
        group = channel.find(f"{QLC_NS}Group")
        colour = channel.find(f"{QLC_NS}Colour")
        if group is None:
            return None
        attribute = QLC_GROUPS.get(group.text or "")
        if group.text == "Intensity" and colour is not None:
            attribute = QLC_COLOURS.get(colour.text or "")
        if attribute is None:
            return None
        if group.get("Byte") == "1":
            return attribute, {"fine": True}
    capabilities = channel.findall(f"{QLC_NS}Capability")
    ranges = [
        ((c.text or "").strip(), int(c.get("Min", 0)), int(c.get("Max", 255)))
        for c in capabilities
        if len(capabilities) > 1
    ]
    return attribute, detail(int(channel.get("Default", 0)), ranges=ranges)


def qlc(folder: Path) -> tuple[list[dict], int]:
    source = {"kind": "Builtin", "library": SOURCES["qlc"]["library"], "licence": SOURCES["qlc"]["licence"]}
    types, skipped = [], 0
    for path in sorted(folder.rglob("*.qxf")):
        root = ET.parse(path).getroot()
        channels = {c.get("Name"): qlc_channel(c) for c in root.findall(f"{QLC_NS}Channel")}
        modes = []
        for m in root.findall(f"{QLC_NS}Mode"):
            names = [c.text for c in sorted(m.findall(f"{QLC_NS}Channel"), key=lambda c: int(c.get("Number", 0)))]
            if not names or not all(channels.get(n) for n in names):
                modes = []
                break
            attrs, details = [], []
            for index, n in enumerate(names):
                attribute, d = channels[n]
                if d.get("fine"):
                    coarse = next((i for i in range(index - 1, -1, -1) if attrs[i] == attribute), None)
                    d = detail(fine_of=coarse)
                attrs.append(attribute)
                details.append(d)
            fine = [channels[n][1].get("fine") for n in names]
            if any(f and d["fine_of"] is None for f, d in zip(fine, details, strict=True)):
                modes = []
                break
            modes.append(mode(m.get("Name", ""), attrs, details))
        if not modes:
            skipped += 1
            continue
        types.append(
            {
                "manufacturer": root.findtext(f"{QLC_NS}Manufacturer", ""),
                "name": root.findtext(f"{QLC_NS}Model", ""),
                "version": None,
                "modes": modes,
                "source": source,
                "changed": False,
            }
        )
    return types, skipped


def write(types: list[dict], out: Path) -> int:
    types.sort(key=lambda t: (t["manufacturer"], t["name"], t["version"] or ""))
    data = json.dumps(types, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    out.parent.mkdir(parents=True, exist_ok=True)
    # mtime 0 keeps the file identical for identical input.
    with gzip.GzipFile(out, "wb", compresslevel=9, mtime=0) as file:
        file.write(data)
    size = out.stat().st_size
    if size > MAX_BYTES:
        raise SystemExit(f"{out} has {size} bytes, more than NFR-031 allows ({MAX_BYTES})")
    return size


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--seed", action="store_true", help="write the generic seed types only")
    parser.add_argument("--ofl", type=Path, help="Open Fixture Library checkout")
    parser.add_argument("--ofl-tag", help="the release tag of that checkout")
    parser.add_argument("--qlc", type=Path, help="QLC+ resources/fixtures folder")
    parser.add_argument("--qlc-tag", help="the release tag of that checkout")
    parser.add_argument("--out", type=Path, default=OUT)
    args = parser.parse_args(argv)
    if args.seed:
        types = seed()
    else:
        if not (args.ofl and args.ofl_tag and args.qlc and args.qlc_tag):
            parser.error("give --seed, or --ofl, --ofl-tag, --qlc and --qlc-tag")
        SOURCES["ofl"]["tag"] = args.ofl_tag
        SOURCES["qlc"]["tag"] = args.qlc_tag
        from_ofl, skipped_ofl = ofl(args.ofl)
        from_qlc, skipped_qlc = qlc(args.qlc)
        print(f"Open Fixture Library {args.ofl_tag}: {len(from_ofl)} types, {skipped_ofl} left out")
        print(f"QLC+ {args.qlc_tag}: {len(from_qlc)} types, {skipped_qlc} left out")
        types = from_ofl + from_qlc
    size = write(types, args.out)
    print(f"wrote {args.out} ({len(types)} types, {size} bytes)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
