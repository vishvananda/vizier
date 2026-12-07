#!/usr/bin/env python3
"""Compatibility entry point for the set-neutral 2ED workflow."""

from __future__ import annotations

import sys

from card_set import cli


if __name__ == "__main__":
    raise SystemExit(cli(["--set-code", "2ED", *sys.argv[1:]]))
