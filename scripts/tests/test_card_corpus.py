from __future__ import annotations

import unittest

from scripts import card_corpus


ORACLE_A = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"
ORACLE_B = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb"


def card(**overrides: object) -> dict:
    return {
        "oracle_id": ORACLE_A,
        "name": "Card",
        "layout": "normal",
        "type_line": "Creature — Bear",
        "legalities": {"standard": "not_legal", "vintage": "legal"},
        "set": "tst",
        "lang": "en",
        "games": ["paper", "mtgo"],
        "released_at": "2026-08-27",
        "reprint": False,
        **overrides,
    }


class PlayableCardTests(unittest.TestCase):
    def test_game_components_are_not_playable_cards(self) -> None:
        for layout in sorted(card_corpus.EXCLUDED_LAYOUTS):
            with self.subTest(layout=layout):
                self.assertEqual(card_corpus.exclusion(card(layout=layout)), f"layout {layout}")
        self.assertEqual(
            card_corpus.exclusion(card(type_line="Stickers")), "sticker sheet"
        )
        for layout in ["normal", "transform", "split", "adventure", "meld", "prepare"]:
            with self.subTest(layout=layout):
                self.assertIsNone(card_corpus.exclusion(card(layout=layout)))

    def test_reversible_printing_uses_its_face_layouts(self) -> None:
        faces = [{"oracle_id": ORACLE_A, "name": "Card", "layout": "token"}] * 2
        self.assertEqual(
            card_corpus.exclusion(card(layout="reversible_card", card_faces=faces)),
            "layout token",
        )

    def test_only_cards_some_format_recognizes_are_playable(self) -> None:
        for status in ["legal", "restricted", "banned"]:
            with self.subTest(status=status):
                self.assertIsNone(
                    card_corpus.exclusion(card(legalities={"legacy": status}))
                )
        for legalities in [{"vintage": "not_legal"}, {}, None]:
            with self.subTest(legalities=legalities):
                self.assertEqual(
                    card_corpus.exclusion(card(legalities=legalities)),
                    card_corpus.NOT_LEGAL,
                )

    def test_planes_and_schemes_count_without_a_format(self) -> None:
        nowhere = {"vintage": "not_legal"}
        for layout in ["planar", "scheme"]:
            with self.subTest(layout=layout):
                self.assertIsNone(card_corpus.exclusion(card(layout=layout, legalities=nowhere)))
        self.assertEqual(
            card_corpus.exclusion(card(layout="vanguard", legalities=nowhere)), "layout vanguard"
        )

    def test_funny_cards_follow_the_same_legality_rule(self) -> None:
        acorn = card(set_type="funny", security_stamp="acorn",
                     legalities={"vintage": "not_legal"})
        black_border = card(set_type="funny", legalities={"vintage": "legal"})
        self.assertEqual(card_corpus.exclusion(acorn), card_corpus.NOT_LEGAL)
        self.assertIsNone(card_corpus.exclusion(black_border))

    def test_the_pipeline_defers_un_set_and_acorn_printings(self) -> None:
        unfinity = card(set="unf", set_type="funny", border_color="black")
        acorn = card(set="mb2", set_type="masters", security_stamp="acorn")
        normal = card(set="m11", set_type="core", border_color="black", security_stamp="oval")
        self.assertEqual(card_corpus.deferral(unfinity), "set type funny")
        self.assertEqual(card_corpus.deferral(acorn), "security stamp acorn")
        self.assertIsNone(card_corpus.deferral(normal))
        self.assertIsNone(card_corpus.deferral(card()))
        # Deferred printings stay playable corpus members.
        for row in (unfinity, acorn):
            self.assertTrue(card_corpus.playable_printing(row, "2026-08-27"))

    def test_printing_must_be_released_english_paper(self) -> None:
        released_by = "2026-08-27"
        self.assertTrue(card_corpus.playable_printing(card(), released_by))
        for label, overrides in {
            "digital": {"games": ["arena"]},
            "foreign": {"lang": "ja"},
            "preview": {"released_at": "2026-08-28"},
            "undated": {"released_at": None},
            "not legal": {"legalities": {"vintage": "not_legal"}},
        }.items():
            with self.subTest(label):
                self.assertFalse(card_corpus.playable_printing(card(**overrides), released_by))

    def test_snapshot_date_comes_from_the_default_card_pin(self) -> None:
        entries = {"default_cards": {"updated_at": "2026-08-27T21:05:41.765+00:00"}}
        self.assertEqual(card_corpus.snapshot_date(entries), "2026-08-27")


class PrintingIdentityTests(unittest.TestCase):
    def test_top_level_identity_wins(self) -> None:
        self.assertEqual(card_corpus.printing_identity(card()), (ORACLE_A, "Card"))

    def test_reversible_faces_supply_one_identity_and_the_oracle_name(self) -> None:
        for names, expected in [
            (["Regent", "Territory"], "Regent // Territory"),
            (["Hellkite", "Hellkite"], "Hellkite"),
        ]:
            with self.subTest(names=names):
                row = card(layout="reversible_card", name=" // ".join([*names, names[0]]),
                           card_faces=[{"oracle_id": ORACLE_A, "name": name} for name in names])
                del row["oracle_id"]
                self.assertEqual(card_corpus.printing_identity(row), (ORACLE_A, expected))

    def test_rows_without_one_face_identity_have_no_identity(self) -> None:
        split = card(layout="reversible_card", card_faces=[
            {"oracle_id": ORACLE_A, "name": "One"}, {"oracle_id": ORACLE_B, "name": "Two"},
        ])
        unnamed = card(layout="reversible_card", card_faces=[{"oracle_id": ORACLE_A}])
        normal = card()
        for row in [split, unnamed, normal]:
            del row["oracle_id"]
        for label, row in [("split", split), ("unnamed", unnamed), ("normal", normal)]:
            with self.subTest(label):
                self.assertIsNone(card_corpus.printing_identity(row))


class OriginalPrintingTests(unittest.TestCase):
    def observe(self, *rows: dict) -> card_corpus.OriginalPrintings:
        originals = card_corpus.OriginalPrintings()
        for row in rows:
            originals.observe(row, row.get("oracle_id"))
        return originals

    def test_original_is_the_paper_printing_not_marked_as_reprint(self) -> None:
        originals = self.observe(
            card(set="lea", released_at="1993-08-05"),
            card(set="2ed", released_at="1993-12-01", reprint=True),
            card(set="ydmu", games=["arena"], released_at="1990-01-01"),
        )
        self.assertEqual(originals.codes(ORACLE_A), {"LEA"})

    def test_digital_original_falls_back_to_the_first_paper_printings(self) -> None:
        originals = self.observe(
            card(set="ymid", games=["arena"], released_at="2021-12-09"),
            card(set="j26", reprint=True, released_at="2025-01-01"),
            card(set="mb2", reprint=True, released_at="2024-08-02"),
            card(set="plst", reprint=True, released_at="2024-08-02"),
            card(set="mb2", reprint=True, released_at="2024-08-02", lang="ja"),
        )
        self.assertEqual(originals.codes(ORACLE_A), {"MB2", "PLST"})

    def test_card_without_any_original_printing_stays_unresolved(self) -> None:
        originals = self.observe(card(set="mb2", reprint=True))
        self.assertIsNone(originals.codes(ORACLE_A))
        self.assertIsNone(originals.codes(ORACLE_B))


if __name__ == "__main__":
    unittest.main()
