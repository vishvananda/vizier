#!/usr/bin/env python3
"""Worktree-local paths for generated card validation views."""

from __future__ import annotations

import hashlib
from pathlib import Path


def output_root(repository: Path) -> Path:
    """Return a stable derived-output root unique to this worktree."""
    resolved = repository.resolve()
    identity = hashlib.sha256(str(resolved).encode()).hexdigest()[:16]
    return resolved / "target" / "card-derived" / identity
