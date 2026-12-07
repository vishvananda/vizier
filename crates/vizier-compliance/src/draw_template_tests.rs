//! Same-tree recipient proof for the draw migration's actual generated cases and legal mutants.
//! Existing `DrawProposal`, target validation and continuous-effect owners are reused.
//! Every issued action is checked through both serialized views and independent roots.
//! Foundation subjects: `spell_draw_untargeted`, `spell_draw_pump` and `spell_draw_damage`;
//! the targeted templates include the departing-target negative draw boundary.

const GENERATE: &str = r#"
import json, sys
from pathlib import Path
root = Path.cwd()
sys.path[:0] = [str(root / 'scripts'), str(root / 'compliance/runner')]
import card_class_cases as classes
import card_class_mutation as mutation
exemplars = [('10E', 'Afflict'), ('10E', 'Aggressive Urge'), ('AFR', 'Shocking Grasp'),
             ('AVR', 'Fleeting Distraction'), ('BLB', 'Playful Shove'), ('CHK', 'Reach Through Mists'),
             ('DOM', 'Befuddle'), ('J25', 'Defiant Strike'), ('JUD', 'Ember Shot'),
             ('JUD', 'Sudden Strength'), ('TDM', 'Rebellious Strike'), ('TSP', 'Bewilder')]
cases, oracle, pairs = {}, [], []
index = classes.foundation_cases(root)
def add(identity, source, check, must_pass=True):
    source = source.replace('tags = [', 'tags = ["boundary:recipient-root-order", ', 1)
    cases[identity] = dict(id=identity, source=source, check=check, must_pass=must_pass, must_be_legal=True)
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
for template in mutation.templates(keywords={'draw-a-card', 'spell-pump-draw', 'spell-damage-draw'}):
    source, check = classes.template_text(index[template.case_id])
    add(template.case_id, source, check)
    identity = mutation.mutant_id(template.case_id, template.removed())
    add(identity, mutation.mutant(source, template.subject, template.keyword, identity,
                                 template.ability, template.option, template.inert), check, False)
print(json.dumps(dict(cases=list(cases.values()), oracle=oracle)))
"#;

pub(crate) fn generated_cases_agree_through_both_recipients() {
    crate::class_template_recipient_tests::prove(GENERATE, 12, 24);
}
