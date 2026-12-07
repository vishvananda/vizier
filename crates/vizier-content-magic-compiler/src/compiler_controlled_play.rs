use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, Register, ValueType,
};

use crate::AbilityAst;
use crate::ability_spec::{EffectSpec, SpellEffectSpec, TargetSpecPredicate, one};
use crate::semantic_tag::procedures::EFFECT_CONTROL_PLAYER_TO_PLAY_CHOSEN_HAND_CARD;

pub(crate) fn controlled_hand_card_play() -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::SpellEffects(SpellEffectSpec {
            additional_costs: Vec::new(),
            targets: vec![one(TargetSpecPredicate::OpponentPlayer)],
            target_count_cost_increase: None,
            mode_choice: None,
            effects: vec![EffectSpec::ControlOpponentToPlayChosenHandCard],
            duration: None,
            casting_restriction: None,
            variable_mana_requirement: None,
            variable_maximum: None,
            variable_definition: None,
            resolution_payment: None,
            resolution_sacrifice: None,
            resolution_object_choice: None,
        }),
        "spell.ordered_effects",
        "control.temporary_player_decision_authority",
    )
}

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
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"e8ad3a77-b293-4d69-b080-27ca9f95d443","name":"Word of Command","layout":"normal","mana_cost":"{B}{B}","type_line":"Instant","oracle_text":"Look at target opponent's hand and choose a card from it. You control that player until Word of Command finishes resolving. The player plays that card if able. While doing so, the player can activate mana abilities only if they're from lands that player controls and only if mana they produce is spent to activate other mana abilities of lands the player controls and/or to play that card. If the chosen card is cast as a spell, you control the player while that spell is resolving."}"#;
        let card =
            crate::compile_oracle_fixture(source, &ruleset).expect("controlled-play card compiles");
        assert_eq!(card.coverage.status, crate::CoverageStatus::Parsed);
        assert_eq!(
            card.abilities[0].spec.effects,
            [EffectSpec::ControlOpponentToPlayChosenHandCard]
        );
        assert!(
            card.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| {
                    matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: ActionKind::ControlPlayerToPlayChosenHandCard,
                            ..
                        }
                    )
                })
        );
    }
}
