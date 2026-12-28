"""Tests of the notices tool (FR-1304 to FR-1307) with a small sample project."""

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import third_party_licences as tool

MIT = """MIT License

Copyright (c) 2019 Ada Example

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software, to deal in the Software without restriction.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND.
"""

APACHE = """                              Apache License
                        Version 2.0, January 2004

   Copyright [yyyy] [name of copyright owner]
"""

BSD3 = """BSD 3-Clause License

Copyright (c) 2013, Julien Example
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted. Neither the name of the copyright holder may be
used to endorse or promote products.
"""

GPL = """GNU GENERAL PUBLIC LICENSE
Version 3, 29 June 2007
"""

OFL = """Copyright (c) 2016 The Inter Project Authors

This Font Software is licensed under the SIL Open Font License, Version 1.1.

SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
"""


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


class Project:
    """A sample project with fake Cargo metadata and client packages."""

    def __init__(self, root: Path):
        self.root = root
        self.packages: list[dict] = []
        self.deps: list[dict] = []
        write(root / "client/bundled-packages.json", '["tiny"]')
        write(
            root / "client/package-lock.json",
            json.dumps({"packages": {"node_modules/tiny": {"version": "1.2.3", "license": "MIT"}}}),
        )
        write(root / "client/node_modules/tiny/LICENSE.md", MIT)
        write(root / "client/src/fonts/LICENSE.txt", OFL)

    def crate(self, name: str, licence: str | None, files: dict[str, str], kind=None, macro=False):
        folder = self.root / "registry" / name
        for file, text in files.items():
            write(folder / file, text)
        write(folder / "Cargo.toml", "")
        self.packages.append(
            {
                "id": name,
                "name": name,
                "version": "0.1.0",
                "license": licence,
                "authors": [],
                "manifest_path": str(folder / "Cargo.toml"),
                "targets": [{"kind": ["proc-macro" if macro else "lib"]}],
            }
        )
        self.deps.append({"pkg": name, "dep_kinds": [{"kind": kind}]})

    def metadata(self) -> dict:
        root = {"id": "root", "name": "root", "version": "0", "targets": [{"kind": ["bin"]}]}
        nodes = [{"id": "root", "deps": self.deps}]
        nodes += [{"id": p["id"], "deps": []} for p in self.packages]
        return {"packages": [root, *self.packages], "resolve": {"root": "root", "nodes": nodes}}

    def run(self, *args: str) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.redirect_stderr(out), contextlib.redirect_stdout(out):
            code = tool.main(list(args), root=self.root, metadata=[self.metadata()])
        return code, out.getvalue()

    @property
    def notices(self) -> Path:
        return self.root / "THIRD_PARTY_LICENSES.txt"


class NoticesTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.project = Project(Path(folder.name))
        self.project.crate("router", "MIT AND BSD-3-Clause", {"LICENSE": MIT, "LICENSE.other": BSD3})
        self.project.crate("dual", "MIT OR Apache-2.0", {"LICENSE-MIT": MIT, "LICENSE-APACHE": APACHE})
        self.project.crate("tester", "GPL-3.0-only", {"LICENSE": GPL}, kind="dev")
        self.project.crate("derive", "GPL-3.0-only", {"LICENSE": GPL}, macro=True)

    def test_lists_each_shipped_component_with_licence_copyright_and_texts_once(self):
        code, output = self.project.run()

        self.assertEqual(code, 0, output)
        text = self.project.notices.read_text(encoding="utf-8")
        for expected in (
            "router 0.1.0",
            "Julien Example",
            "dual 0.1.0",
            "tiny 1.2.3",
            "Inter",
            "The Inter Project Authors",
            "SIL OPEN FONT LICENSE",
            "Neither the name",
            "SQLite",
            "public domain",
        ):
            self.assertIn(expected, text)
        self.assertEqual(text.count("Permission is hereby granted"), 1)
        # Neither a dev dependency nor a proc-macro is in the program.
        self.assertNotIn("tester", text)
        self.assertNotIn("derive 0.1.0", text)

    def test_refuses_a_component_outside_the_allow_list_and_keeps_the_file(self):
        write(self.project.notices, "old\n")
        self.project.crate("copyleft", "GPL-3.0-only", {"LICENSE": GPL})

        code, output = self.project.run()

        self.assertNotEqual(code, 0)
        self.assertIn("copyleft", output)
        self.assertEqual(self.project.notices.read_text(encoding="utf-8"), "old\n")

    def test_refuses_a_component_without_licence_or_licence_text(self):
        for name, licence, files in (
            ("nameless", None, {"LICENSE": MIT}),
            ("textless", "MIT", {}),
        ):
            with self.subTest(name):
                self.setUp()
                self.project.crate(name, licence, files)

                code, output = self.project.run()

                self.assertNotEqual(code, 0)
                self.assertIn(name, output)
                self.assertFalse(self.project.notices.exists())

    def test_takes_a_text_the_crate_lacks_from_tools_licences(self):
        self.project.crate("textless", "MIT", {})
        write(self.project.root / "tools/licences/textless.txt", MIT.replace("Ada", "Bea"))

        code, output = self.project.run()

        self.assertEqual(code, 0, output)
        self.assertIn("Bea Example", self.project.notices.read_text(encoding="utf-8"))

    def test_check_passes_for_a_current_file_also_with_windows_line_ends(self):
        self.project.run()
        text = self.project.notices.read_text(encoding="utf-8")
        self.project.notices.write_bytes(text.replace("\n", "\r\n").encode())

        code, output = self.project.run("--check")

        self.assertEqual(code, 0, output)

    def test_check_fails_for_a_stale_file_and_leaves_it(self):
        self.project.run()
        self.project.crate("added", "MIT", {"LICENSE": MIT})
        before = self.project.notices.read_bytes()

        code, output = self.project.run("--check")

        self.assertNotEqual(code, 0)
        self.assertIn("python tools/third_party_licences.py", output)
        self.assertEqual(self.project.notices.read_bytes(), before)


if __name__ == "__main__":
    unittest.main()
