use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, Register, ValueType,
};

#[cfg(test)]
use crate::ActivationTiming;
use crate::ability_spec::EffectSpec;
use crate::semantic_tag::procedures::EFFECT_MAY_CAST_CREATURE_CARD_FACE_DOWN;

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    matches!(effect, EffectSpec::MayCastCreatureCardFaceDown).then(|| {
        let player = Register::new(0, ValueType::Player);
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![player],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::MayCastCreatureCardFaceDown),
            ]),
            operations: vec![
                Operation::ApplyAction {
                    kind: ActionKind::MayCastCreatureCardFaceDown,
                    inputs: vec![player],
                    continuation_slot: Some(0),
                    item_bound: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Return,
            ],
        }
    })
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let tag = match effect {
        EffectSpec::MayCastCreatureCardFaceDown => EFFECT_MAY_CAST_CREATURE_CARD_FACE_DOWN,
        _ => return false,
    };
    hash.tag(tag);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn face_down_cast_compiles_from_oracle_text() {
        crate::compiler_hideaway::tests::assert_hideaway_compiler_contract();
        crate::compiler_manifest::tests::assert_manifest_regressions();
        crate::compiler_cloak::tests::assert_cloak_compiler_contract();
        crate::compiler_morph::tests::assert_morph_regressions();
        crate::compiler_disguise::tests::assert_disguise_regressions();
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"05ac866d-0405-4d25-986a-c10fcfc097e6","name":"Illusionary Mask","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{X}: You may choose a creature card in your hand whose mana cost could be paid by some amount of, or all of, the mana you spent on {X}. If you do, you may cast that card face down as a 2/2 creature spell without paying its mana cost. If the creature that spell becomes as it resolves has not been turned face up and would assign or deal damage, be dealt damage, or become tapped, instead it's turned face up and assigns or deals damage, is dealt damage, or becomes tapped. Activate only as a sorcery."}"#;
        let card = crate::compile_oracle_fixture(source, &ruleset).expect("face-down casting");
        let ability = &card.abilities[0];
        let activation = ability
            .spec
            .activation
            .as_ref()
            .expect("face-down cast activation");
        assert_eq!(activation.timing, ActivationTiming::Sorcery);
        assert!(
            ability
                .program
                .required_capabilities
                .contains(&Capability::CoreAction(
                    ActionKind::MayCastCreatureCardFaceDown
                ))
        );
        assert!(matches!(
            ability.program.operations.as_slice(),
            [
                Operation::ApplyAction {
                    kind: ActionKind::MayCastCreatureCardFaceDown,
                    ..
                },
                Operation::Return
            ]
        ));
    }
}
