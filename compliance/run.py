#!/usr/bin/env python3
"""Run the portable Magic compliance corpus."""

from pathlib import Path
import sys


ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / "runner"))

from mtg_compliance.cli import main  # noqa: E402


if __name__ == "__main__":
    raise SystemExit(main())
