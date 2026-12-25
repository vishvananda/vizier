use super::super::tests::audit;
use super::*;
use crate::oracle_node::frame::CastingForm;

const BARGAIN: &str =
    "Bargain (You may sacrifice an artifact, enchantment, or token as you cast this spell.)";

#[test]
fn a_target_of_the_bargained_spell_alone_gives_two_forms() {
    let text = format!(
        "{BARGAIN}\nIf this spell was bargained, target land you control becomes a 3/3 Elemental creature with haste that's still a land.\nSearch your library for a basic land card, reveal it, put it into your hand, then shuffle."
    );
    let audits = audit("Sorcery", &text);
    let Some(NodeAbility::Group(group)) = audits.first().and_then(|row| row.lowered.as_ref())
    else {
        panic!("{audits:?}");
    };
    assert_eq!((group.keyword, group.listed), ("Bargain", true));
    let [part] = group.parts.as_slice() else {
        panic!("{group:?}");
    };
    let NodeAbility::Spell(body) = &part.ability else {
        panic!("{part:?}");
    };
    let modes = body.modes.as_ref().expect("two forms");
    assert_eq!(
        modes.casting_form,
        Some(CastingForm::Branch(crate::CastingBranchSpec::Bargain))
    );
    let [ordinary, bargained] = modes.modes.as_slice() else {
        panic!("{modes:?}");
    };
    assert!(ordinary.targets.is_empty());
    assert_eq!(bargained.targets.len(), 1);
}

#[test]
fn another_cost_is_no_bargain() {
    let cost: ir::Cost = serde_json::from_value(serde_json::json!({"parts": []})).unwrap();
    assert!(!printed_cost(&cost));
}
