#!/usr/bin/env python3
"""Compatibility wrapper for exact-gap Unlimited scaffolding."""

from __future__ import annotations

import sys

from card_scaffold import main


if __name__ == "__main__":
    sys.argv[1:1] = ["--set-code", "2ED", "--gap", "exact"]
    raise SystemExit(main())
