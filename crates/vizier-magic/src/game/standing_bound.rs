//! Read the public, computed input of a standing spell rule at the cast.
//!
//! The inline program comes from the validated static contribution. It has no
//! authority to mutate the game, and is evaluated in the source's perspective.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::RuleOperand;
use vizier_rules::{Operation, Program, QueryKind, SelectorKind, ValueType};

use super::evaluator::{EvaluationContinuationExt as _, RuntimeValue, sequence};
use super::query::RulesQuery;
use super::turn::LiveStaticRestriction;
use crate::state::{EvaluationContinuation, ObjectReference, ObjectRole};

/// Read one counted bound. An unavailable source, invalid program, missing
/// register, or indeterminate value refuses the rule rather than supplying 0.
pub(super) fn value(
    query: RulesQuery<'_>,
    live: &LiveStaticRestriction,
    operand: &RuleOperand,
) -> Option<i64> {
    let (program, register) = match operand {
        RuleOperand::Counted { program, register } => (program.as_ref(), *register),
        RuleOperand::Word(_)
        | RuleOperand::You
        | RuleOperand::ChosenPlayer
        | RuleOperand::Source
        | RuleOperand::SourcePower
        | RuleOperand::SourceToughness
        | RuleOperand::HostPower
        | RuleOperand::HostToughness
        | RuleOperand::Number(_) => return None,
    };
    if live.fixed_player.is_some() || !public_program(program, register) {
        return None;
    }
    let object = query.object(live.source)?;
    match &object.role {
        ObjectRole::Permanent(permanent) if !permanent.phased_out => {}
        ObjectRole::Permanent(_)
        | ObjectRole::Spell(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. }
        | ObjectRole::ZoneCard => return None,
    }
    let current = query.current_characteristics_shared(live.source).ok()?;
    let controller = query.current_controller(live.source).ok()??;
    let source = ObjectReference::Live(live.source);
    let verification = query.pack.ruleset().verify(program).ok()?;
    let mut continuation = EvaluationContinuation::new(
        program,
        vec![
            RuntimeValue::Object(source),
            RuntimeValue::Player(controller),
        ],
        verification.register_count,
        verification.worst_case_work,
    )
    .ok()?;
    let query = query
        .for_guard(&current.text_substitutions)
        .after_every_layer();
    let chunk = continuation
        .resume(&query, query.pack.ruleset(), program, sequence::Mode::Drain)
        .ok()?;
    if !chunk.complete
        || chunk.stop != sequence::Stop::Complete
        || !chunk.effects.is_empty()
        || continuation.state.invalid_registers.contains(&register)
    {
        return None;
    }
    let RuntimeValue::Int(value) = continuation
        .registers
        .values
        .get_mut(usize::from(register))?
        .take()?
    else {
        return None;
    };
    Some(value)
}

/// The declared-rule reader also permits hidden-zone reads. This boundary
/// accepts only public player history and the control flow that sums it.
fn public_program(program: &Program, register: u16) -> bool {
    let [source, controller] = program.parameters.as_slice() else {
        return false;
    };
    let [body @ .., Operation::Return] = program.operations.as_slice() else {
        return false;
    };
    source.value_type == ValueType::Object
        && controller.value_type == ValueType::Player
        && vizier_content_magic::guards_declared_rule(program)
        && vizier_rules::verify(program, &vizier_rules::NativeRegistry::default()).is_ok()
        && public_operations(body)
        && writes_computed_int(body, register)
}

fn writes_computed_int(operations: &[Operation], register: u16) -> bool {
    operations.iter().any(|operation| {
        if let Operation::Query { out, .. } | Operation::CheckedAdd { out, .. } = operation {
            out.index == register && out.value_type == ValueType::Int
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            writes_computed_int(then_operations, register)
                || writes_computed_int(else_operations, register)
        } else if let Operation::ForEach { operations, .. } = operation {
            writes_computed_int(operations, register)
        } else {
            false
        }
    })
}

fn public_operations(operations: &[Operation]) -> bool {
    operations.iter().all(|operation| match operation {
        Operation::ConstInt { .. } | Operation::CheckedAdd { .. } => true,
        Operation::Query { kind, .. } => matches!(
            kind,
            QueryKind::PlayerFact
                | QueryKind::PlayersAreOpponents
                | QueryKind::PlayerLifeTotal
                | QueryKind::PlayerHandSize
        ),
        Operation::Select { selector, .. } => matches!(
            selector,
            SelectorKind::PlayersInTurnOrder | SelectorKind::PlayersOfTheGame
        ),
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => public_operations(then_operations) && public_operations(else_operations),
        Operation::ForEach { operations, .. } => public_operations(operations),
        Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }
        | Operation::ConstSubtype { .. }
        | Operation::LoadCapture { .. }
        | Operation::ResolveRegion { .. }
        | Operation::SelectMatching { .. }
        | Operation::SelectEntering { .. }
        | Operation::CountMoves { .. }
        | Operation::AggregateObjects { .. }
        | Operation::ValidateTarget { .. }
        | Operation::CalculateCost { .. }
        | Operation::PayCost { .. }
        | Operation::Choose { .. }
        | Operation::Capture { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::IntegerFunction { .. }
        | Operation::AsTarget { .. }
        | Operation::ProposeEvent { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ProposeZoneMoveThen { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::NativeCall { .. }
        | Operation::ApplyAction { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitSpellCostAdjustment { .. }
        | Operation::ChangeSpell { .. }
        | Operation::EmitPlayPermission { .. }
        | Operation::EmitProtection { .. }
        | Operation::EmitProhibition { .. }
        | Operation::EmitDamageRule { .. }
        | Operation::EmitRestriction { .. }
        | Operation::EmitGraveyardExile { .. }
        | Operation::Simultaneous { .. }
        | Operation::Return
        | Operation::Fail { .. }
        | Operation::ChooseOutsideCard { .. } => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use vizier_rules::{
        CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
        PlayerFact, ProgramKind, RegionKind, Register,
    };

    fn history_program() -> Program {
        let source = Register::new(0, ValueType::Object);
        let controller = Register::new(1, ValueType::Player);
        let total = Register::new(2, ValueType::Int);
        let players = Register::new(3, ValueType::PlayerSet);
        let player = Register::new(4, ValueType::Player);
        let opponent = Register::new(5, ValueType::Bool);
        let fact = Register::new(6, ValueType::Int);
        let amount = Register::new(7, ValueType::Int);
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::TriggerCondition,
            parameters: vec![source, controller],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::StateQuery,
                Capability::CandidateSelection,
            ]),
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
                Operation::Return,
            ],
        }
    }

    #[test]
    fn reads_live_source_and_refuses_unavailable_values() {
        use crate::game::test_support::node_fixture_pack;
        use crate::state::ZoneKind;
        use crate::{MagicEngine, PuzzleCard, PuzzleSetup};
        use vizier_core::{MatchId, PlayerId};

        let pack = node_fixture_pack(
            r#"{"oracle_id":"00000000-0000-4000-8000-0000000bc465","name":"Standing Source","layout":"normal","mana_cost":"{2}","type_line":"Enchantment","oracle_text":"You may cast spells as though they had flash."}"#,
        );
        let definition = pack.id_for_name("Standing Source").expect("source");
        let engine = MagicEngine::new_puzzle(
            MatchId([46; 16]),
            [46; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards: vec![PuzzleCard {
                    definition,
                    owner: PlayerId(1),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                }],
            },
        )
        .expect("puzzle");
        let source = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .find(|object| engine.card_definition(*object) == Some(definition))
            .expect("standing source on battlefield");
        let query = engine.rules_query();
        let rules = query.live_static_restrictions().expect("live restrictions");
        let live = rules
            .iter()
            .find(|rule| rule.source == source)
            .expect("standing source's live rule");
        assert_eq!(live.source, source);
        assert!(matches!(
            &live.restriction,
            vizier_content_magic::StaticRestriction::SpellRule { changes, .. }
                if changes.as_slice() == [vizier_rules::SpellChange::AsThoughFlash]
        ));
        let counted = RuleOperand::Counted {
            program: Box::new(history_program()),
            register: 2,
        };
        assert_eq!(value(query, live, &counted), Some(0));
        assert_eq!(value(query, live, &RuleOperand::Number(0)), None);
        let missing = RuleOperand::Counted {
            program: Box::new(history_program()),
            register: 99,
        };
        assert_eq!(value(query, live, &missing), None);
        let mut unknown = history_program();
        let Operation::ForEach { operations, .. } = &mut unknown.operations[2] else {
            panic!("expected loop");
        };
        let Operation::If {
            then_operations, ..
        } = &mut operations[1]
        else {
            panic!("expected opponent guard");
        };
        let Operation::ConstInt { value: tag, .. } = &mut then_operations[0] else {
            panic!("expected fact tag");
        };
        *tag = -1;
        let unknown = RuleOperand::Counted {
            program: Box::new(unknown),
            register: 2,
        };
        assert_eq!(value(query, live, &unknown), None);
        let mut fixed = live.clone();
        fixed.fixed_player = Some(PlayerId(1));
        assert_eq!(value(query, &fixed, &counted), None);
    }

    #[test]
    fn accepts_public_opponent_history_and_its_accumulator() {
        let program = history_program();
        assert!(vizier_content_magic::guards_declared_rule(&program));
        assert!(vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).is_ok());
        assert!(public_program(&program, 2));
        assert!(!public_program(&program, 0));
        assert!(!public_program(&program, 99));
    }

    #[test]
    fn accepts_public_queries_at_top_level_and_inside_the_loop() {
        let mut program = history_program();
        let life = Register::new(8, ValueType::Int);
        program.operations.insert(
            1,
            Operation::Query {
                out: life,
                kind: QueryKind::PlayerLifeTotal,
                inputs: vec![program.parameters[1]],
            },
        );
        assert!(public_program(&program, life.index));

        let Operation::ForEach {
            item, operations, ..
        } = &mut program.operations[3]
        else {
            panic!("expected the opponent loop");
        };
        let Operation::If {
            then_operations, ..
        } = &mut operations[1]
        else {
            panic!("expected the opponent guard");
        };
        then_operations.insert(
            0,
            Operation::Query {
                out: Register::new(9, ValueType::Int),
                kind: QueryKind::PlayerHandSize,
                inputs: vec![*item],
            },
        );
        assert!(public_program(&program, 2));
    }

    #[test]
    fn refuses_hidden_reads_and_malformed_source_parameters() {
        let mut program = history_program();
        program.operations.insert(
            1,
            Operation::ResolveRegion {
                out: Register::new(8, ValueType::Region),
                kind: RegionKind::Library,
                owner: Some(program.parameters[1]),
            },
        );
        assert!(!public_program(&program, 2));

        let mut program = history_program();
        program.parameters.remove(0);
        assert!(!public_program(&program, 2));
        let mut program = history_program();
        program.operations.pop();
        assert!(!public_program(&program, 2));

        let mut program = history_program();
        let Operation::ForEach { operations, .. } = &mut program.operations[2] else {
            panic!("expected loop");
        };
        let Operation::If {
            then_operations, ..
        } = &mut operations[1]
        else {
            panic!("expected guard");
        };
        let Operation::Query { inputs, .. } = &mut then_operations[1] else {
            panic!("expected fact query");
        };
        inputs[0] = Register::new(99, ValueType::Player);
        assert!(!public_program(&program, 2));

        let mut program = history_program();
        let Operation::ForEach { operations, .. } = &mut program.operations[2] else {
            panic!("expected loop");
        };
        let Operation::If {
            then_operations, ..
        } = &mut operations[1]
        else {
            panic!("expected guard");
        };
        let Operation::Query { kind, .. } = &mut then_operations[1] else {
            panic!("expected query");
        };
        *kind = QueryKind::ObjectPower;
        assert!(!public_program(&program, 2));
    }
}
