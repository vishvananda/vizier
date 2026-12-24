use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, Register, ValueType,
};

use crate::ability_spec::EffectSpec;
#[cfg(test)]
use crate::ability_spec::TargetSpecPredicate;
use crate::semantic_tag::procedures::EFFECT_CONTROL_PLAYER_TO_PLAY_CHOSEN_HAND_CARD;

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    if !matches!(effect, EffectSpec::ControlOpponentToPlayChosenHandCard) {
        return None;
    }
    let player = Register::new(0, ValueType::Player);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ControlPlayerToPlayChosenHandCard),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::ControlPlayerToPlayChosenHandCard,
                inputs: vec![player],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if !matches!(effect, EffectSpec::ControlOpponentToPlayChosenHandCard) {
        return false;
    }
    hash.tag(EFFECT_CONTROL_PLAYER_TO_PLAY_CHOSEN_HAND_CARD);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controlled_play_compiles_from_oracle_text() {
        use crate::oracle_node::CompilePath;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"e8ad3a77-b293-4d69-b080-27ca9f95d443","name":"Word of Command","layout":"normal","mana_cost":"{B}{B}","type_line":"Instant","oracle_text":"Look at target opponent's hand and choose a card from it. You control that player until Word of Command finishes resolving. The player plays that card if able. While doing so, the player can activate mana abilities only if they're from lands that player controls and only if mana they produce is spent to activate other mana abilities of lands the player controls and/or to play that card. If the chosen card is cast as a spell, you control the player while that spell is resolving."}"#;
        let source = serde_json::from_str(source).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.expect("controlled-play card compiles");
        assert_eq!(card.coverage.status, crate::CoverageStatus::Parsed);
        let ability = &card.abilities[0];
        assert_eq!(ability.spec.targets.len(), 1);
        assert_eq!(
            ability.spec.targets[0].predicate,
            TargetSpecPredicate::OpponentPlayer
        );
        assert!(matches!(ability.program.operations.as_slice(), [
            Operation::ApplyAction { kind: ActionKind::ControlPlayerToPlayChosenHandCard, inputs, continuation_slot: Some(0), item_bound: MAXIMUM_BOUNDED_ITEMS },
            Operation::Return,
        ] if inputs.as_slice() == ability.program.parameters.as_slice()));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
