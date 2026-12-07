//! Recipient proof for the class generator's actual cases, including its composed mutants.

// Read the generator at this tree rather than retaining generated cases that can drift from it.
const GENERATE: &str = r#"
import json, sys
from pathlib import Path
root = Path.cwd()
sys.path[:0] = [str(root / 'scripts'), str(root / 'compliance/runner')]
import card_class_cases as classes
import card_class_mutation as mutation
exemplars = [('USG', 'Hollow Dogs'), ('AKH', 'Graceful Cat'), ('APC', 'Flowstone Charger'),
             ('M15', 'Borderland Marauder'), ('EMN', 'Brazen Wolves'), ('POR', 'Charging Paladin'),
             ('M10', 'Bramble Creeper'), ('M12', 'Benalish Veteran'), ('M14', 'Charging Griffin'),
             ('NPH', 'Kiln Walker'), ('POR', 'Charging Bandits'), ('SHM', 'Hungry Spriggan')]
cases, oracle, pairs = {}, [], []
index = classes.foundation_cases(root)
def add(identity, source, check, must_pass=True):
    source = source.replace('tags = [', 'tags = ["boundary:recipient-root-order", ', 1)
    cases[identity] = dict(id=identity, source=source, check=check, must_pass=must_pass)
for code, name in exemplars:
    card = classes.candidate(root, code, name)
    oracle.append(card)
    generated = classes.cases(root, code, card, index)
    assert generated, name
    for identity, (_, source, check) in generated.items():
        add(identity, source, check)
    pairs.extend(classes.coverage(card).pairs)
for identity, case in mutation.pair_cases(root, pairs, index).items():
    add(identity, case.mtg, case.check, case.must_pass)
for template in mutation.templates(keywords={'attacks-self-pump'}):
    source, check = classes.template_text(index[template.case_id])
    add(template.case_id, source, check)
    identity = mutation.mutant_id(template.case_id, template.removed())
    add(identity, mutation.mutant(source, template.subject, template.keyword, identity,
                                 template.ability, template.option, template.inert), check, False)
print(json.dumps(dict(cases=list(cases.values()), oracle=oracle)))
"#;

pub(super) fn generated_cases_agree_through_both_recipients() {
    crate::class_template_recipient_tests::prove(GENERATE, 12, 26);
}
