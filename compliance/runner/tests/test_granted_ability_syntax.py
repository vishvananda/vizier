import unittest

from mtg_compliance.syntax import SyntaxFailure, parse_document, print_document


def source(action, version=5):
    return f'''compliance = {version};
id = "foundation.granted.parser";
case = "granted activation reference";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
state {{ mana A = {{ black: 1 }}; }}
actions {{ {action} }}
'''


class GrantedAbilitySyntaxTests(unittest.TestCase):
    def test_round_trip_preserves_granting_alias_and_slot(self):
        text = source('A activate $source ability granted $grant slot 1 targeting $target;')
        document = parse_document(text, 'input')
        reparsed = parse_document(print_document(document), 'input')
        self.assertEqual([token.semantic() for token in document.statements[-1].children[0].head],
                         [token.semantic() for token in reparsed.statements[-1].children[0].head])

    def test_rejects_invalid_provenance_and_slot(self):
        for tail in ('grant slot 1', '@grant slot 1', '$grant slot 0',
                     '$grant slot -1', '$grant slot 4294967296', '$grant 1', '$grant slot'):
            with self.subTest(tail=tail), self.assertRaises(SyntaxFailure):
                parse_document(source(f'A activate $source ability granted {tail};'), 'input')
        with self.assertRaises(SyntaxFailure):
            parse_document(source('A activate $source ability granted $grant slot 1;', 3), 'input')
        parse_document(source('A activate $source ability printed 1;', 3), 'input')


if __name__ == '__main__':
    unittest.main()
