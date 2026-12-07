from dataclasses import FrozenInstanceError, replace
from pathlib import Path
import unittest

from mtg_compliance.syntax import (
    Limits, Span, Statement, SyntaxFailure, Token, lex, parse_document,
    print_document, validate_document_limits,
)


ROOT = Path(__file__).resolve().parents[2]


class SyntaxTests(unittest.TestCase):
    def test_compact_nodes_preserve_fields_rewrites_and_locations(self) -> None:
        tokens = lex('# comment\nword "é";', "compact.mtg")
        self.assertEqual(tokens, [
            Token("word", "word", Span("compact.mtg", 2, 1, 10)),
            Token("string", "é", Span("compact.mtg", 2, 6, 15)),
            Token("symbol", ";", Span("compact.mtg", 2, 9, 18)),
            Token("eof", "", Span("compact.mtg", 2, 10, 19)),
        ])
        statement = Statement(tuple(tokens[:-2]), None, tokens[0].span)
        rewritten = replace(statement, children=(statement,))
        self.assertIsNone(statement.children)
        self.assertEqual(rewritten.children, (statement,))
        for value, field in [(tokens[0].span, "line"), (tokens[0], "value"), (statement, "head")]:
            with self.subTest(node=type(value).__name__):
                self.assertFalse(hasattr(value, "__dict__"))
                with self.assertRaises(FrozenInstanceError):
                    setattr(value, field, None)

    def test_valid_vectors_round_trip(self) -> None:
        directory = ROOT / "spec" / "vectors" / "valid"
        for path in sorted(directory.glob("*.mtg")):
            with self.subTest(path=path.name):
                document = parse_document(path.read_text(), "input", str(path))
                printed = print_document(document)
                reparsed = parse_document(printed, "input", f"{path}:printed")
                self.assertEqual(document.semantic(), reparsed.semantic())

    def test_invalid_vectors_fail(self) -> None:
        directory = ROOT / "spec" / "vectors" / "invalid"
        for path in sorted(directory.glob("*.mtg")):
            with self.subTest(path=path.name), self.assertRaises(SyntaxFailure):
                parse_document(path.read_text(), "input", str(path))

    def test_byte_limit_is_enforced(self) -> None:
        with self.assertRaisesRegex(SyntaxFailure, "byte limit"):
            parse_document("x" * 20, "input", limits=Limits(input_bytes=10))

    def test_failure_carries_source_location(self) -> None:
        with self.assertRaisesRegex(SyntaxFailure, r"fixture.mtg:1:1"):
            parse_document("@;", "input", "fixture.mtg")

    def test_typed_limit_check_agrees_with_parser_on_valid_trees(self) -> None:
        for path in sorted((ROOT / "spec/vectors/valid").glob("*.mtg")):
            text = path.read_text()
            document = parse_document(text, "input", str(path))
            limits = [Limits(statements=n) for n in (0, 1, 8, 16, 100_000)]
            limits += [Limits(nested_blocks=n) for n in (0, 1, 2, 64)]
            limits += [Limits(list_items=n) for n in (0, 1, 2, 8, 100_000)]
            for limit in limits:
                with self.subTest(path=path.name, limit=limit):
                    try:
                        parse_document(text, "input", str(path), limit)
                    except SyntaxFailure as expected:
                        with self.assertRaises(SyntaxFailure) as actual:
                            validate_document_limits(document, limit)
                        self.assertEqual(actual.exception.reason, expected.reason)
                    else:
                        validate_document_limits(document, limit)


if __name__ == "__main__":
    unittest.main()
