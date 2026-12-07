//! Paired recipient proof for the actual migrated explore template instances.
const GENERATE: &str = r#"
import json, sys
from pathlib import Path
root = Path.cwd()
sys.path[:0] = [str(root / 'scripts'), str(root / 'compliance/runner')]
import card_class_cases as classes
exemplars = [('2X2', "Seekers' Squire"), ('XLN', "Seekers' Squire"),
             ('J25', "Ixalli's Diviner"), ('XLN', "Ixalli's Diviner"),
             ('J25', 'Merfolk Branchwalker'), ('XLN', 'Merfolk Branchwalker')]
cases, oracle = {}, []
index = classes.foundation_cases(root)
for code, name in exemplars:
    card = classes.candidate(root, code, name)
    oracle.append(card)
    generated = classes.cases(root, code, card, index)
    assert len(generated) == 5, (code, name, generated.keys())
    for identity, (_, source, check) in generated.items():
        source = source.replace('tags = [', 'tags = ["boundary:recipient-root-order", ', 1)
        cases[identity] = dict(id=identity, source=source, check=check, must_pass=True,
                               must_be_legal=True)
print(json.dumps(dict(cases=list(cases.values()), oracle=oracle)))
"#;

pub(super) fn generated_cases_agree_through_both_recipients() {
    crate::class_template_recipient_tests::prove(GENERATE, 6, 30);
}
