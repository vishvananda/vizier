"""The independent parts of a hosted verification.

A hosted job has a time limit and the speed of its machine varies, so the
workflow runs the parts side by side. Each stage belongs to one part. The
pinned tools and the build cache are checked in every part.
"""

from __future__ import annotations

from typing import Sequence, TypeVar

import validation_plan

Stage = TypeVar("Stage")

SHARED = ("toolchain", "build-cache")
PARTS: dict[str, tuple[str, ...]] = {
    "checks": (
        "format",
        "card-scale-architecture",
        "structure",
        "dependency-policy",
        "research-provenance",
        "clippy-all-features",
        "verify-runner-self-test",
        "unlimited-tracker",
        "cardpack",
        "unlimited-playtest-cardpack",
        "supported-playtest-cardpack",
    ),
    "card-sets": ("card-sets",),
    "tests": (
        "workspace-test-build",
        "workspace-tests",
        "required-analysis-tests",
        "protocol-minimal-check",
        "client-transcript-build",
        "client-transcript",
        "client-wasm-build",
        "wasm-abi",
    ),
    "conformance": ("compliance-release-adapter", "conformance"),
}


def select(stages: Sequence[Stage], part: str | None) -> tuple[Stage, ...]:
    """The stages of one part in their order, or all of them without a part.

    A stage without a part, and a part without one of its stages or of their
    prerequisites, is refused: no check may leave the hosted gate unseen.
    """
    if part is None:
        return tuple(stages)
    names = [stage.name for stage in stages]
    owned = [*SHARED, *(name for members in PARTS.values() for name in members)]
    if sorted(names) != sorted(owned):
        difference = ", ".join(sorted(set(names) ^ set(owned))) or "a stage has two parts"
        raise ValueError(f"the hosted parts do not hold each stage once: {difference}")
    wanted = {*SHARED, *PARTS[part]}
    return validation_plan.ordered(tuple(stage for stage in stages if stage.name in wanted))
