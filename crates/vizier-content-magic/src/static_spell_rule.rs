//! Decoding of a static `ChangeSpell` rule: what the rules let each spell of
//! the named players do while its source applies it (rules 601.3b and 611.3).

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{
    CastOrigin, IntegerComparison, ObjectNumber, ObjectPredicate, Operation, Program, ProgramKind,
    ProhibitedPlayers, QueryKind, Register, SelectorKind, SpellAbility, SpellChange,
    SpellFrequency, StandingSpan, ValueType, history_predicate,
};

use crate::{RuleOperand, StaticRestriction, StaticRestrictionError};

/// Whether a cast-trigger grant reads exactly one computed mana-value bound.
/// Standing-rule constraints and the validity of the input are checked by the
/// decoder, not by this predicate-and-changes helper.
#[must_use]
pub fn counted_cascade_predicate_is_supported(
    predicate: &ObjectPredicate,
    changes: &[SpellChange],
) -> bool {
    matches!(changes, [SpellChange::GrantAbility(SpellAbility::Cascade)])
        && matches!(
            predicate,
            ObjectPredicate::CompareInput {
                number: ObjectNumber::ManaValue,
                comparison: IntegerComparison::LessThanOrEqual,
                input: 0,
            }
        )
}

/// The static spell rule that a program states. `None` is a program without
/// this operation. An error is a malformed program with it.
pub(crate) fn restriction(
    program: &Program,
) -> Option<Result<StaticRestriction, StaticRestrictionError>> {
    let [
        constants @ ..,
        Operation::ChangeSpell {
            inputs,
            next: Some(next),
            changes,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let standing = next.standing?;
    if next
        .predicate
        .as_ref()
        .is_some_and(|predicate| counted_cascade_predicate_is_supported(predicate, changes))
    {
        return Some(counted_restriction(
            program, constants, inputs, next, changes,
        ));
    }
    // The history retains one payment fact, not arbitrary predicates on
    // vanished mana sources. Require the exact subtype operand and frame.
    let paid = next.first_paid_cast(changes)
        && program.parameters.is_empty()
        && matches!(constants, [Operation::ConstSubtype { value, .. }] if value == "Treasure");
    if standing.origin == Some(CastOrigin::OutsideHand)
        && (!next.first_cast_trigger(changes) || next.predicate.is_some())
    {
        return Some(Err(StaticRestrictionError));
    }
    if program.kind != ProgramKind::ContinuousContribution
        || !program.captures.is_empty()
        || !program.required_capabilities.is_empty()
        || next.this_turn
        || changes.is_empty()
        || !changes
            .iter()
            .all(|change| change.stands() && change.is_positive())
        || !crate::static_cost_filtered::source_bound(program, constants.len(), inputs)
        || !next
            .predicate
            .as_ref()
            .map_or(constants.is_empty(), |predicate| {
                paid || crate::granted_spell_predicate_is_supported(predicate, changes)
            })
        || standing.frequency == SpellFrequency::FirstEachTurn
            && !paid
            && !next.predicate.as_ref().is_none_or(history_predicate)
    {
        return Some(Err(StaticRestrictionError));
    }
    let words = constants
        .iter()
        .zip(inputs)
        .map(|(constant, input)| {
            if let Operation::ConstSubtype { out, value } = constant
                && out == input
                && out.value_type == ValueType::Subtype
                && !value.is_empty()
            {
                Some(value.clone())
            } else {
                None
            }
        })
        .collect::<Option<Vec<_>>>();
    Some(
        words
            .map(|words| StaticRestriction::SpellRule {
                rule: standing,
                changes: changes.clone(),
                predicate: next.predicate.clone(),
                words,
                bound: None,
            })
            .ok_or(StaticRestrictionError),
    )
}

/// Decode a read-only prefix, retaining its result as an internal operand.
fn counted_restriction(
    program: &Program,
    reads: &[Operation],
    inputs: &[Register],
    next: &vizier_rules::NextSpell,
    changes: &[SpellChange],
) -> Result<StaticRestriction, StaticRestrictionError> {
    let standing = next.standing.ok_or(StaticRestrictionError)?;
    let [source, controller] = program.parameters.as_slice() else {
        return Err(StaticRestrictionError);
    };
    let [input] = inputs else {
        return Err(StaticRestrictionError);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.captures.is_empty()
        || source.value_type != ValueType::Object
        || controller.value_type != ValueType::Player
        || input.value_type != ValueType::Int
        || standing.players != ProhibitedPlayers::Controller
        || standing.frequency != SpellFrequency::Every
        || standing.origin != Some(CastOrigin::Hand)
        || standing.span != StandingSpan::Static
        || next.this_turn
        || next.origin.is_some()
        || !public_reads(reads)
        || !writes_computed_int(reads, *input)
    {
        return Err(StaticRestrictionError);
    }
    let operands = crate::static_block_rule::counted_operands(program, reads, inputs)
        .ok_or(StaticRestrictionError)?;
    // A loop accumulator starts as ConstInt but is computed by the loop.
    // counted_operands classifies the initial constant as a literal, so retain
    // the read program when the input is subsequently computed as well.
    let counted = match operands.as_slice() {
        [RuleOperand::Counted { program, register }] if *register == input.index => {
            program.as_ref().clone()
        }
        [RuleOperand::Number(_)] => {
            let mut operations = reads.to_vec();
            operations.push(Operation::Return);
            Program {
                version: program.version,
                continuation_version: program.continuation_version,
                kind: ProgramKind::TriggerCondition,
                parameters: program.parameters.clone(),
                captures: Vec::new(),
                required_capabilities: program.required_capabilities.clone(),
                operations,
            }
        }
        _ => return Err(StaticRestrictionError),
    };
    if !crate::guards_declared_rule(&counted)
        || vizier_rules::verify(&counted, &vizier_rules::NativeRegistry::default()).is_err()
    {
        return Err(StaticRestrictionError);
    }
    let bound = RuleOperand::Counted {
        program: Box::new(counted),
        register: input.index,
    };
    Ok(StaticRestriction::SpellRule {
        rule: standing,
        changes: changes.to_vec(),
        predicate: next.predicate.clone(),
        words: Vec::new(),
        bound: Some(bound),
    })
}

// Keep the admitted vocabulary in sync with standing_bound::public_operations.
// The declared-rule gate separately checks that the reads are legal here.
fn public_reads(operations: &[Operation]) -> bool {
    operations.iter().all(|operation| {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            public_reads(then_operations) && public_reads(else_operations)
        } else if let Operation::ForEach { operations, .. } = operation {
            public_reads(operations)
        } else {
            matches!(
                operation,
                Operation::ConstInt { .. }
                    | Operation::CheckedAdd { .. }
                    | Operation::Query {
                        kind: QueryKind::PlayerFact | QueryKind::PlayersAreOpponents,
                        ..
                    }
                    | Operation::Select {
                        selector: SelectorKind::PlayersInTurnOrder | SelectorKind::PlayersOfTheGame,
                        ..
                    }
            )
        }
    })
}

// A literal alone is not a counted bound. The compiler's accumulator is
// initialized outside the loop and updated inside its guarded body.
fn writes_computed_int(operations: &[Operation], input: Register) -> bool {
    operations.iter().any(|operation| {
        if let Operation::Query { out, .. } | Operation::CheckedAdd { out, .. } = operation {
            *out == input
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            writes_computed_int(then_operations, input)
                || writes_computed_int(else_operations, input)
        } else if let Operation::ForEach { operations, .. } = operation {
            writes_computed_int(operations, input)
        } else {
            false
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_rules::{
        Capability, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, NextSpell, PlayerFact, RegionKind,
        StandingSpells,
    };

    fn predicate() -> ObjectPredicate {
        ObjectPredicate::CompareInput {
            number: ObjectNumber::ManaValue,
            comparison: IntegerComparison::LessThanOrEqual,
            input: 0,
        }
    }

    // The register allocation and operations emitted by player_facts::count ->
    // player_count::facts for OpponentsOf(AbilityController), TotalAmount.
    fn counted_program() -> Program {
        let source = Register::new(0, ValueType::Object);
        let controller = Register::new(1, ValueType::Player);
        let total = Register::new(2, ValueType::Int);
        let players = Register::new(3, ValueType::PlayerSet);
        let player = Register::new(4, ValueType::Player);
        let opponent = Register::new(5, ValueType::Bool);
        let fact = Register::new(6, ValueType::Int);
        let amount = Register::new(7, ValueType::Int);
        Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::ContinuousContribution,
            parameters: vec![source, controller],
            captures: Vec::new(),
            required_capabilities: [Capability::StateQuery, Capability::CandidateSelection].into(),
            operations: vec![
                Operation::ConstInt {
                    out: total,
                    value: 0,
                },
                Operation::Select {
                    out: players,
                    selector: SelectorKind::PlayersInTurnOrder,
                    inputs: Vec::new(),
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::ForEach {
                    collection: players,
                    item: player,
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                    authority: IterationAuthority::FiniteCollection,
                    operations: vec![
                        Operation::Query {
                            out: opponent,
                            kind: QueryKind::PlayersAreOpponents,
                            inputs: vec![controller, player],
                        },
                        Operation::If {
                            condition: opponent,
                            then_operations: vec![
                                Operation::ConstInt {
                                    out: fact,
                                    value: i64::from(PlayerFact::LifeLost.tag()),
                                },
                                Operation::Query {
                                    out: amount,
                                    kind: QueryKind::PlayerFact,
                                    inputs: vec![player, fact],
                                },
                                Operation::CheckedAdd {
                                    out: total,
                                    left: total,
                                    right: amount,
                                },
                            ],
                            else_operations: Vec::new(),
                        },
                    ],
                },
                Operation::ChangeSpell {
                    inputs: vec![total],
                    next: Some(NextSpell {
                        predicate: Some(predicate()),
                        this_turn: false,
                        standing: Some(StandingSpells {
                            players: ProhibitedPlayers::Controller,
                            frequency: SpellFrequency::Every,
                            origin: Some(CastOrigin::Hand),
                            span: StandingSpan::Static,
                        }),
                        origin: None,
                    }),
                    changes: vec![SpellChange::GrantAbility(SpellAbility::Cascade)],
                },
                Operation::Return,
            ],
        }
    }

    #[test]
    fn counted_cascade_decodes_opponents_life_lost_accumulator() {
        let program = counted_program();
        let operands = crate::static_block_rule::counted_operands(
            &program,
            &program.operations[..3],
            &[Register::new(2, ValueType::Int)],
        )
        .expect("declared-rule read");
        assert!(matches!(operands.as_slice(), [RuleOperand::Number(0)]));
        let StaticRestriction::SpellRule {
            bound:
                Some(RuleOperand::Counted {
                    program: read,
                    register,
                }),
            words,
            ..
        } = crate::decode_static_restriction(&program).expect("counted standing rule")
        else {
            panic!("expected a counted bound")
        };
        assert!(words.is_empty());
        assert_eq!(register, 2);
        assert_eq!(read.kind, ProgramKind::TriggerCondition);
        assert_eq!(read.parameters, program.parameters);
        assert_eq!(&read.operations[..3], &program.operations[..3]);
        assert!(matches!(read.operations.last(), Some(Operation::Return)));
        assert!(crate::guards_declared_rule(&read));
        assert!(public_reads(&read.operations[..3]));
        assert!(writes_computed_int(
            &read.operations[..3],
            Register::new(register, ValueType::Int)
        ));
        assert!(vizier_rules::verify(&read, &vizier_rules::NativeRegistry::default()).is_ok());
    }

    #[test]
    fn counted_cascade_refuses_malformed_and_nonpublic_reads() {
        let original = counted_program();
        let mut cases = Vec::new();
        let mut p = original.clone();
        if let Operation::ChangeSpell { inputs, .. } = &mut p.operations[3] {
            inputs[0] = Register::new(8, ValueType::Int);
        }
        cases.push(p);
        let mut p = original.clone();
        if let Operation::ChangeSpell { inputs, .. } = &mut p.operations[3] {
            inputs[0] = Register::new(2, ValueType::Player);
        }
        cases.push(p);
        let mut p = original.clone();
        if let Operation::ChangeSpell { inputs, .. } = &mut p.operations[3] {
            inputs.push(Register::new(0, ValueType::Object));
        }
        cases.push(p);
        let mut p = original.clone();
        if let Operation::ForEach { operations, .. } = &mut p.operations[2]
            && let Operation::Query { inputs, .. } = &mut operations[0]
        {
            inputs[0] = Register::new(9, ValueType::Player);
        }
        cases.push(p);
        let mut p = original.clone();
        if let Operation::ForEach { operations, .. } = &mut p.operations[2]
            && let Operation::If {
                then_operations, ..
            } = &mut operations[1]
            && let Operation::CheckedAdd { right, .. } = &mut then_operations[2]
        {
            *right = Register::new(9, ValueType::Int);
        }
        cases.push(p);
        let mut p = original.clone();
        p.required_capabilities.remove(&Capability::StateQuery);
        cases.push(p);
        let mut p = original.clone();
        p.required_capabilities
            .remove(&Capability::CandidateSelection);
        cases.push(p);
        let mut p = original.clone();
        p.operations.insert(
            1,
            Operation::ResolveRegion {
                out: Register::new(8, ValueType::Region),
                kind: RegionKind::Library,
                owner: Some(Register::new(1, ValueType::Player)),
            },
        );
        cases.push(p);
        let mut p = original.clone();
        p.operations[2] = Operation::Query {
            out: Register::new(2, ValueType::Int),
            kind: QueryKind::PlayerLifeTotal,
            inputs: vec![Register::new(1, ValueType::Player)],
        };
        cases.push(p);
        let mut p = original.clone();
        p.operations.remove(2);
        cases.push(p); // The initialized literal is not a computed bound.
        for (index, program) in cases.iter().enumerate() {
            assert!(
                crate::decode_static_restriction(program).is_err(),
                "case {index}: {program:?}"
            );
        }
    }

    #[test]
    fn counted_cascade_keeps_standing_and_predicate_limits() {
        let changes = [SpellChange::GrantAbility(SpellAbility::Cascade)];
        assert!(counted_cascade_predicate_is_supported(
            &predicate(),
            &changes
        ));
        assert!(!crate::granted_spell_predicate_is_supported(
            &predicate(),
            &changes
        ));
        assert!(!counted_cascade_predicate_is_supported(
            &predicate(),
            &[SpellChange::GrantAbility(SpellAbility::Storm)]
        ));
        for wrong in [
            ObjectPredicate::CompareInput {
                number: ObjectNumber::ManaValue,
                comparison: IntegerComparison::LessThanOrEqual,
                input: 1,
            },
            ObjectPredicate::CompareInput {
                number: ObjectNumber::Power,
                comparison: IntegerComparison::LessThanOrEqual,
                input: 0,
            },
            ObjectPredicate::CompareInput {
                number: ObjectNumber::ManaValue,
                comparison: IntegerComparison::LessThan,
                input: 0,
            },
        ] {
            assert!(!counted_cascade_predicate_is_supported(&wrong, &changes));
        }
        let original = counted_program();
        let mut cases = Vec::new();
        let mut p = original.clone();
        if let Operation::ChangeSpell {
            next: Some(next), ..
        } = &mut p.operations[3]
        {
            next.standing.as_mut().unwrap().origin = Some(CastOrigin::Exile);
        }
        cases.push(p);
        let mut p = original.clone();
        if let Operation::ChangeSpell {
            next: Some(next), ..
        } = &mut p.operations[3]
        {
            next.standing.as_mut().unwrap().frequency = SpellFrequency::FirstEachTurn;
        }
        cases.push(p);
        let mut p = original.clone();
        if let Operation::ChangeSpell {
            next: Some(next), ..
        } = &mut p.operations[3]
        {
            next.standing.as_mut().unwrap().players = ProhibitedPlayers::Opponents;
        }
        cases.push(p);
        let mut p = original;
        if let Operation::ChangeSpell {
            next: Some(next), ..
        } = &mut p.operations[3]
        {
            next.this_turn = true;
        }
        cases.push(p);
        for program in cases {
            assert!(crate::decode_static_restriction(&program).is_err());
        }
    }

    #[test]
    fn ordinary_subtype_and_source_rule_remains_supported() {
        let mut program = counted_program();
        let word = Register::new(3, ValueType::Subtype);
        let source = Register::new(0, ValueType::Object);
        program.parameters = vec![source];
        program.required_capabilities.clear();
        program.operations = vec![
            Operation::ConstSubtype {
                out: word,
                value: "Wizard".into(),
            },
            Operation::ChangeSpell {
                inputs: vec![word, source],
                next: Some(NextSpell {
                    predicate: Some(ObjectPredicate::Subtype(0)),
                    this_turn: false,
                    origin: None,
                    standing: Some(StandingSpells {
                        players: ProhibitedPlayers::Controller,
                        frequency: SpellFrequency::Every,
                        origin: Some(CastOrigin::Hand),
                        span: StandingSpan::Static,
                    }),
                }),
                changes: vec![SpellChange::GrantAbility(SpellAbility::Cascade)],
            },
            Operation::Return,
        ];
        assert!(matches!(crate::decode_static_restriction(&program),
            Ok(StaticRestriction::SpellRule { words, bound: None, .. }) if words == ["Wizard"]));
    }
}
