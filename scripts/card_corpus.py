#!/usr/bin/env python3
"""Own the rule for which Scryfall cards belong in the playable paper corpus.

The set importer applies this rule to each printing and the corpus coverage
report applies it to each Oracle card. Both read the same Oracle-level facts:
layout, type line and legalities.

The card pipeline plans only part of the corpus: `deferral` names the playable
printings it leaves out of its pending pool for now.
"""

from __future__ import annotations


# Game components that are not cards a player puts in a deck: tokens and
# emblems are created by effects, art-series and Jumpstart front cards are
# collectibles, and vanguards are oversized avatars for a casual variant.
# Planes, phenomena and schemes stay in the corpus: their rules are rules
# 901 and 904, and a player brings them in a deck of their own.
EXCLUDED_LAYOUTS = frozenset({
    "art_series",
    "double_faced_token",
    "emblem",
    "front_card",
    "token",
    "vanguard",
})
# No tournament format lists planes and schemes, so their legalities say
# nothing. The comprehensive rules define the variants that use them.
VARIANT_LAYOUTS = frozenset({"planar", "scheme"})
# Unfinity sticker sheets "are not cards and have no characteristics"
# (CR 123.2); Scryfall still lists them with the normal layout.
NON_CARD_TYPE_LINES = frozenset({"Stickers"})
# A card that some format lists as legal, restricted or banned is a card the
# tournament rules recognize. Silver-bordered and acorn-stamped cards, playtest
# cards, holiday and challenge-deck cards are "not_legal" everywhere.
RECOGNIZED_STATUSES = frozenset({"legal", "restricted", "banned"})


def printing_identity(printing: dict) -> tuple[str, str] | None:
    """Return the printing's Oracle ID and Oracle name, or None if it has none.

    A reversible card prints one Oracle card on both sides. Scryfall gives the
    row no top-level Oracle ID and a name that repeats a face, so the identity
    comes from the faces, which must agree on one Oracle card.
    """
    oracle_id = printing.get("oracle_id")
    if isinstance(oracle_id, str):
        return oracle_id, printing.get("name")
    if printing.get("layout") != "reversible_card":
        return None
    faces = printing.get("card_faces")
    if not isinstance(faces, list) or not faces:
        return None
    face_ids = {face.get("oracle_id") for face in faces if isinstance(face, dict)}
    if len(face_ids) != 1 or not all(isinstance(value, str) for value in face_ids):
        return None
    names = [face.get("name") for face in faces]
    if not all(isinstance(name, str) and name for name in names):
        return None
    return face_ids.pop(), " // ".join(dict.fromkeys(names))


def card_layouts(card: dict) -> set[str]:
    layouts = {card.get("layout")}
    if card.get("layout") == "reversible_card":
        layouts |= {
            face.get("layout") for face in card.get("card_faces") or []
            if isinstance(face, dict)
        }
    return layouts


def exclusion(card: dict) -> str | None:
    """Name why an Oracle card or one of its printings is not a playable card.

    The facts read here are Oracle-level, so an Oracle entry and each of its
    printings reach the same answer.
    """
    component = non_card_component(card)
    if component is not None:
        return component
    if card_layouts(card) & VARIANT_LAYOUTS:
        return None
    if not recognized_by_tournament_rules(card):
        return NOT_LEGAL
    return None


NOT_LEGAL = "not legal in any format"


def non_card_component(card: dict) -> str | None:
    layouts = card_layouts(card) & EXCLUDED_LAYOUTS
    if layouts:
        return f"layout {sorted(layouts)[0]}"
    if card.get("type_line") in NON_CARD_TYPE_LINES:
        return "sticker sheet"
    return None


def recognized_by_tournament_rules(card: dict) -> bool:
    legalities = card.get("legalities")
    return isinstance(legalities, dict) and any(
        status in RECOGNIZED_STATUSES for status in legalities.values()
    )


def is_paper_printing(printing: dict) -> bool:
    games = printing.get("games")
    return isinstance(games, list) and "paper" in games


def is_released_english_paper_printing(printing: dict, released_by: str) -> bool:
    """Whether a player could hold this English paper printing on the snapshot date.

    Previewed printings of unreleased products stay out until a later snapshot:
    their text and membership are not final.
    """
    released_at = printing.get("released_at")
    return (
        printing.get("lang") == "en"
        and is_paper_printing(printing)
        and isinstance(released_at, str)
        and released_at <= released_by
    )


def playable_printing(printing: dict, released_by: str) -> bool:
    return (
        is_released_english_paper_printing(printing, released_by)
        and exclusion(printing) is None
    )


# The card pipeline leaves Un-set ("funny") printings and acorn-stamped cards
# out of its pending pool (owner decision, 2026-09-26). Black-bordered Unfinity
# cards are playable, but many lean on Attractions and other Un-set rules: a
# scry foundation parked when its exemplar was an Attraction. The rule reads
# per printing, so a card also printed in a normal set stays pending there.
DEFERRED_SET_TYPES = frozenset({"funny"})
DEFERRED_SECURITY_STAMPS = frozenset({"acorn"})


def deferral(printing: dict) -> str | None:
    """Name why the card pipeline does not plan this printing, or None if it does.

    A deferred printing stays a corpus member: set imports, coverage and the
    cards already verified or released are unchanged.
    """
    if printing.get("set_type") in DEFERRED_SET_TYPES:
        return f"set type {printing['set_type']}"
    if printing.get("security_stamp") in DEFERRED_SECURITY_STAMPS:
        return f"security stamp {printing['security_stamp']}"
    return None


def snapshot_date(manifest_entries: dict) -> str:
    """The default-card snapshot date that bounds which printings are released."""
    return manifest_entries["default_cards"]["updated_at"].split("T", 1)[0]


class OriginalPrintings:
    """Collect each Oracle card's original paper printing sets from a snapshot.

    The original printing is the English paper printing Scryfall does not mark
    as a reprint. A card first printed only in a digital product, such as an
    Alchemy card later reprinted in Mystery Booster 2, has no such printing;
    its first English paper printing stands in for it. A card with no original
    printing at all has inconsistent source data and stays unresolved.
    """

    def __init__(self) -> None:
        self.paper: dict[str, set[str]] = {}
        self.digital: set[str] = set()
        self.first_paper: dict[str, tuple[str, set[str]]] = {}

    def observe(self, printing: dict, oracle_id: str | None) -> None:
        code = printing.get("set")
        if not isinstance(oracle_id, str) or not isinstance(code, str):
            return
        if printing.get("lang") != "en":
            return
        paper = is_paper_printing(printing)
        if printing.get("reprint") is False:
            if paper:
                self.paper.setdefault(oracle_id, set()).add(code.upper())
            else:
                self.digital.add(oracle_id)
        released_at = printing.get("released_at")
        if paper and isinstance(released_at, str):
            date, codes = self.first_paper.get(oracle_id, (released_at, set()))
            if released_at < date:
                date, codes = released_at, set()
            if released_at == date:
                codes.add(code.upper())
            self.first_paper[oracle_id] = (date, codes)

    def codes(self, oracle_id: str) -> set[str] | None:
        if oracle_id in self.paper:
            return self.paper[oracle_id]
        if oracle_id in self.digital and oracle_id in self.first_paper:
            return self.first_paper[oracle_id][1]
        return None
