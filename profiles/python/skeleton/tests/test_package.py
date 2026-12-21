"""Smoke test that keeps CI meaningful before the first requirement exists.

Real tests reference what they verify with a comment: @req followed by the ID.
"""

import app


def test_version_is_set():
    assert app.__version__
