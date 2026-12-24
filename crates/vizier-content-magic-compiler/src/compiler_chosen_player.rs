use std::collections::BTreeSet;

use crate::HandSizeDifference;
use crate::compiler_clause_parts::{ClauseCursor, take_source_reference};
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, Register, ValueType,
};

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
            assert_hand_size_damage(&compiled.abilities[1].program, minus, false);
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
        assert_eq!(
            compiled.abilities[1]
                .spec
                .trigger
                .as_ref()
                .unwrap()
                .controller_scope,
            crate::TriggerControllerScope::ChosenPlayer
        );
        assert_hand_size_damage(&compiled.abilities[1].program, 3, true);
    }

    fn assert_hand_size_damage(program: &vizier_rules::Program, value: i64, reverse: bool) {
        use vizier_rules::{ProposalKind, QueryKind};

        let [player] = program.parameters.as_slice() else {
            panic!("expected trigger player");
        };
        let mut hand = None;
        let mut constant = None;
        let mut difference = None;
        let mut damage = false;
        for operation in &program.operations {
            match operation {
                Operation::Query {
                    out,
                    kind: QueryKind::PlayerHandSize,
                    inputs,
                } => {
                    assert_eq!(inputs, &[*player]);
                    hand = Some(*out);
                }
                Operation::ConstInt { out, value: actual } => {
                    assert_eq!(*actual, value);
                    constant = Some(*out);
                }
                Operation::CheckedSubtractFloorZero { out, left, right } => {
                    assert_eq!(
                        (Some(*left), Some(*right)),
                        if reverse {
                            (constant, hand)
                        } else {
                            (hand, constant)
                        }
                    );
                    assert!(hand.is_some() && constant.is_some());
                    difference = Some(*out);
                }
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs,
                } => {
                    assert_eq!(inputs, &[*player, difference.expect("difference")]);
                    damage = true;
                }
                _ => {}
            }
        }
        assert!(damage);
    }
}
