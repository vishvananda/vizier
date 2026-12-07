use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, Register, SelectorKind, ValueType,
};

use crate::AbilityAst;
use crate::ability_spec::{EffectSpec, SpellEffectSpec};
use crate::semantic_tag::procedures::EFFECT_EQUALIZE_LANDS_HANDS_CREATURES;

pub(crate) fn equalize_lands_hands_creatures() -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::SpellEffects(SpellEffectSpec {
            additional_costs: Vec::new(),
            targets: Vec::new(),
            target_count_cost_increase: None,
            mode_choice: None,
            effects: vec![EffectSpec::EqualizeLandsHandsCreatures],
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
        "multiplayer.apnap_simultaneous_equalization",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    matches!(effect, EffectSpec::EqualizeLandsHandsCreatures).then(|| {
        let players = Register::new(0, ValueType::PlayerSet);
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::RegionQuery,
                Capability::StateQuery,
                Capability::CoreAction(ActionKind::EqualizeLandHandCreatureCounts),
            ]),
            operations: vec![
                Operation::Select {
                    out: players,
                    selector: SelectorKind::PlayersInTurnOrder,
                    inputs: Vec::new(),
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::ApplyAction {
                    kind: ActionKind::EqualizeLandHandCreatureCounts,
                    inputs: vec![players],
                    continuation_slot: Some(0),
                    item_bound: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Return,
            ],
        }
    })
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if !matches!(effect, EffectSpec::EqualizeLandsHandsCreatures) {
        return false;
    }
    hash.tag(EFFECT_EQUALIZE_LANDS_HANDS_CREATURES);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equalization_compiles_from_oracle_text() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"17fa98cd-ed8f-483f-9525-7e989a82ebb2","name":"Generic Equalization","layout":"normal","mana_cost":"{1}{W}","type_line":"Sorcery","oracle_text":"Each player chooses a number of lands they control equal to the number of lands controlled by the player who controls the fewest, then sacrifices the rest. Players discard cards and sacrifice creatures the same way."}"#;
        let card = crate::compile_oracle_fixture(source, &ruleset).expect("equalization compiles");
        assert_eq!(card.abilities.len(), 1);
        assert_eq!(
            card.abilities[0].spec.effects,
            [EffectSpec::EqualizeLandsHandsCreatures]
        );
        assert_eq!(card.coverage.status, crate::CoverageStatus::Parsed);
        assert!(
            card.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::EqualizeLandHandCreatureCounts,
                        ..
                    }
                ))
        );
    }
}
