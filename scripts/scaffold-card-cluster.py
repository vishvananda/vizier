#!/usr/bin/env python3
"""Command-line entry point for set-neutral card-cluster scaffolding."""

from card_scaffold import main


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, KeyError) as error:
        print(error)
        raise SystemExit(2) from error
