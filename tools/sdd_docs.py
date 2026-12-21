#!/usr/bin/env python3
"""Build the specification as HTML (and PDF) into build/docs/.

    python tools/sdd_docs.py          # build/docs/specification.html
    python tools/sdd_docs.py --pdf    # also build/docs/specification.pdf

The document contains the whole specification, the decisions and the
traceability matrix as its last chapter, with working links between them.

Needs Asciidoctor (`gem install asciidoctor asciidoctor-pdf`). Warnings fail
the build, so broken cross references never reach a published document.
Standard library only, Python 3.11+.
"""

from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "build" / "docs"
INDEX = ROOT / "docs" / "index.adoc"


def run(cmd: list[str]) -> int:
    print("$ " + " ".join(cmd), flush=True)
    return subprocess.call(cmd, cwd=ROOT)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--pdf", action="store_true", help="also build PDF files")
    a = ap.parse_args(argv)
    html = shutil.which("asciidoctor")
    if not html:
        print("asciidoctor not found: gem install asciidoctor")
        return 2
    OUT.mkdir(parents=True, exist_ok=True)
    attrs = ["-a", f"revdate={date.today().isoformat()}", "--failure-level", "WARN"]
    rc = 0
    rc |= run([html, *attrs, "-o", str(OUT / "specification.html"), str(INDEX)])
    if a.pdf:
        pdf = shutil.which("asciidoctor-pdf")
        if not pdf:
            print("asciidoctor-pdf not found: gem install asciidoctor-pdf")
            return 2
        rc |= run([pdf, *attrs, "-o", str(OUT / "specification.pdf"), str(INDEX)])
    if rc == 0:
        print(f"built: {', '.join(sorted(p.name for p in OUT.iterdir()))} in {OUT.relative_to(ROOT)}")
    return 1 if rc else 0


if __name__ == "__main__":
    sys.exit(main())
