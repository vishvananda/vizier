use std::collections::BTreeSet;

use crate::compiler_clause_parts::{ClauseCursor, take_source_reference};
use crate::{
    AbilityAst, EffectSpec, HandSizeDifference, SourceTapCondition, TriggerControllerScope,
};
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, Register, ValueType,
};

pub(crate) fn upkeep_damage(
    difference: HandSizeDifference,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::step_trigger_ast(
            crate::TriggerStep::Upkeep,
            TriggerControllerScope::ChosenPlayer,
            SourceTapCondition::Any,
            crate::EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::PlayerChangeByHandSize {
                    player: crate::TriggerPlayer::ActivePlayer,
                    proposal: ProposalKind::Damage,
                    difference,
                },
            },
        ),
        "trigger.chosen_player_upkeep_hand_size_change",
        "trigger.chosen_player_dynamic_hand_change",
    )
}

pub(crate) fn choose_entries(
    choices: Vec<crate::EntryValueKind>,
) -> (AbilityAst, &'static str, &'static str) {
    use crate::EntryValueKind::{BasicLandType, Opponent};
    let (syntax, mechanic) = match choices.as_slice() {
        [Opponent] => ("replacement.as_enters_choose_opponent", "choice.opponent"),
        [BasicLandType] => (
            "replacement.as_enters_choose_basic_land_type",
            "choice.basic_land_type",
        ),
        _ => ("replacement.as_enters_choose_values", "choice.entry_values"),
    };
    (
        crate::ability_spec::static_effect_ast(EffectSpec::EntersChooseValues {
            choices: choices.into(),
        }),
        syntax,
        mechanic,
    )
}

pub(super) fn split_tapped_entry(clause: &str) -> Option<(&str, &str)> {
    let (lead, _) = clause.split_once(". As ")?;
    let lead = &clause[..=lead.len()];
    let mut cursor = ClauseCursor::new(lead);
    take_source_reference(&mut cursor)?;
    cursor.take(" enters tapped.").then_some(())?;
    if !cursor.is_finished() {
        return None;
    }
    let rest = &clause[lead.len() + 1..];
    has_printed_entry_choice(rest)?;
    Some((lead, rest))
}

/// Recognize the clause boundary for source spans and renderer comparisons.
fn has_printed_entry_choice(clause: &str) -> Option<()> {
    let mut cursor = ClauseCursor::new(clause);
    cursor.take("As ").then_some(())?;
    take_source_reference(&mut cursor)?;
    cursor.take(" enters, choose ").then_some(())?;
    if cursor.take("two basic land types.") {
        return cursor.is_finished().then_some(());
    }
    for _ in 0..16 {
        [
            "an opponent",
            "a color other than white",
            "a color other than blue",
            "a color other than black",
            "a color other than red",
            "a color other than green",
            "a color",
            "a creature type",
            "a basic land type",
        ]
        .into_iter()
        .find(|choice| cursor.take(choice))?;
        if cursor.take(".") {
            return cursor.is_finished().then_some(());
        }
        (cursor.take(", and ") || cursor.take(" and ") || cursor.take(", ")).then_some(())?;
    }
    None
}

pub(super) fn hand_size_change_program(
    difference: HandSizeDifference,
    proposal: ProposalKind,
) -> Program {
    let player = Register::new(0, ValueType::Player);
    let hand_size = Register::new(1, ValueType::Int);
    let constant = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    let (left, right, value) = match difference {
        HandSizeDifference::HandSizeMinus(value) => (hand_size, constant, value),
        HandSizeDifference::ConstantMinusHandSize(value) => (constant, hand_size, value),
    };
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            match proposal {
                ProposalKind::Damage => Capability::DamageProposal,
                ProposalKind::LifeChange => Capability::LifeChangeProposal,
                _ => unreachable!("hand-size change uses a player-change proposal"),
            },
        ]),
        operations: vec![
            Operation::Query {
                out: hand_size,
                kind: QueryKind::PlayerHandSize,
                inputs: vec![player],
            },
            Operation::ConstInt {
                out: constant,
                value,
            },
            Operation::CheckedSubtractFloorZero {
                out: amount,
                left,
                right,
            },
            Operation::ProposeEvent {
                kind: proposal,
                inputs: vec![player, amount],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
mod tests {
    use vizier_rules::{ActionKind, Operation};

    #[test]
    fn exact_clauses_compile_across_identities_and_operands() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (oracle_id, name, minus) in [
            (
                "00000000-0000-0000-0000-000000000001",
                "First Hand Gauge",
                2,
            ),
            (
                "00000000-0000-0000-0000-000000000002",
                "Second Hand Gauge",
                7,
            ),
        ] {
            let source = format!(
                r#"{{"oracle_id":"{oracle_id}","name":"{name}","layout":"normal","mana_cost":"{{1}}","type_line":"Artifact","oracle_text":"As this artifact enters, choose an opponent.\nAt the beginning of the chosen player's upkeep, this artifact deals X damage to that player, where X is the number of cards in their hand minus {minus}."}}"#
            );
            let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect(name);
            assert_eq!(compiled.abilities.len(), 2);
            assert!(matches!(
                compiled.abilities[0].ast,
                crate::AbilityAst::StaticEffects { ref effects, .. }
                    if effects == &[crate::EffectSpec::EntersChooseValues {
                        choices: vec![crate::EntryValueKind::Opponent].into(),
                    }]
            ));
            assert_eq!(
                crate::decode_static_operation(&compiled.abilities[0].program),
                Ok(crate::StaticOperation::EntersChooseValues {
                    choices: vec![crate::EntryValueKind::Opponent],
                })
            );
            assert!(
                compiled.abilities[0]
                    .program
                    .operations
                    .iter()
                    .any(|operation| matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: ActionKind::ChooseEntryValue,
                            ..
                        }
                    ))
            );
            assert!(
                compiled.abilities[0]
                    .program
                    .operations
                    .iter()
                    .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
            );
            assert!(matches!(
                &compiled.abilities[1].ast,
                crate::AbilityAst::TriggeredEffects { trigger, effects, .. }
                    if trigger.controller_scope == crate::TriggerControllerScope::ChosenPlayer
                        && matches!(effects.as_slice(), [crate::EffectSpec::TriggerPlayerChange {
                            effect: crate::TriggerEffect::PlayerChangeByHandSize {
                        proposal: vizier_rules::ProposalKind::Damage,
                        difference: crate::HandSizeDifference::HandSizeMinus(value),
                        ..
                    }}] if *value == minus)
            ));
            assert_eq!(
                compiled.abilities[1]
                    .spec
                    .trigger
                    .as_ref()
                    .expect("upkeep trigger")
                    .controller_scope,
                crate::TriggerControllerScope::ChosenPlayer
            );
        }
    }

    #[test]
    fn opposite_hand_size_difference_uses_the_same_trigger_shape() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000003","name":"Reverse Hand Gauge","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"As this artifact enters, choose an opponent.\nAt the beginning of the chosen player's upkeep, this artifact deals X damage to that player, where X is 3 minus the number of cards in their hand."}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("reverse hand gauge");
        assert!(matches!(
            &compiled.abilities[1].ast,
            crate::AbilityAst::TriggeredEffects { effects, .. }
                if matches!(effects.as_slice(), [crate::EffectSpec::TriggerPlayerChange {
                    effect: crate::TriggerEffect::PlayerChangeByHandSize {
                    difference: crate::HandSizeDifference::ConstantMinusHandSize(3),
                    ..
                }}])
        ));
    }
}
