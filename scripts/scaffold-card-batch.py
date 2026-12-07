#!/usr/bin/env python3
"""Scaffold a named batch, including already-parsed card identities."""

from card_scaffold import batch_main


if __name__ == "__main__":
    try:
        raise SystemExit(batch_main())
    except (OSError, ValueError, KeyError) as error:
        print(error)
        raise SystemExit(2) from error
