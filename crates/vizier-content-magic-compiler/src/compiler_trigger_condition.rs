use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    Operation, Program, ProgramKind, QueryKind, Register, SelectorKind, ValueType,
};

use crate::{AbilitySpec, EffectCondition, EffectRecipient, TriggerConditionSpec};

pub(super) fn program(spec: &AbilitySpec) -> Option<Program> {
    if let Some(condition) = spec
        .trigger
        .as_ref()?
        .observation_condition
        .as_ref()
        .and_then(crate::TriggerObservationCondition::event_condition)
    {
        return Some(condition.clone());
    }
    intervening(spec)
}

/// The program of an intervening "if" beside an event condition, which the
/// condition program of the ability holds.
pub(super) fn beside_event(spec: &AbilitySpec) -> Option<Program> {
    spec.trigger
        .as_ref()?
        .observation_condition
        .as_ref()
        .and_then(crate::TriggerObservationCondition::event_condition)?;
    intervening(spec)
}

fn intervening(spec: &AbilitySpec) -> Option<Program> {
    let conditions = match spec.trigger.as_ref()?.intervening_condition.as_ref()? {
        TriggerConditionSpec::Program(program) => return Some((**program).clone()),
        TriggerConditionSpec::DepartedObjectHadCounters => {
            return Some(vizier_content_magic::departed_counter_condition_program());
        }
        TriggerConditionSpec::SourceToughnessAtMost(maximum) => {
            return Some(vizier_content_magic::source_toughness_condition::program(
                *maximum,
            ));
        }
        TriggerConditionSpec::CaseUnsolved(condition) => {
            if let crate::EffectCondition::Program(program) = condition.as_ref() {
                return Some((**program).clone());
            }
            return crate::compiler_case::count_condition(condition)
                .or_else(|| all_source_conditions(std::slice::from_ref(condition.as_ref())));
        }
        TriggerConditionSpec::MeldPartners => {
            return Some(crate::compiler_meld_program::condition());
        }
        TriggerConditionSpec::All(conditions) if !conditions.is_empty() => conditions,
        TriggerConditionSpec::SpellManaSpentGreaterThanSourcePowerOrToughness => {
            return Some(vizier_content_magic::increment_condition_program());
        }
        TriggerConditionSpec::EnteringCreatureGreaterPowerOrToughness => {
            return Some(vizier_content_magic::evolve_condition_program());
        }
        TriggerConditionSpec::SourceControllerCelebration => {
            return Some(crate::compiler_celebration::condition_program());
        }
        TriggerConditionSpec::SourceControllerPermanentLeftBattlefieldThisTurn => {
            return Some(crate::compiler_revolt::condition_program());
        }
        TriggerConditionSpec::SourceControllerAttackedThisTurn => {
            return Some(crate::compiler_raid::condition_program());
        }
        TriggerConditionSpec::SourceControllerDidNotAttackThisTurn => {
            return Some(crate::compiler_raid_not_attacked::condition_program());
        }
        TriggerConditionSpec::UniqueGreatestLifePlayerExists => {
            return Some(unique_greatest_life_player_exists());
        }
        TriggerConditionSpec::PermanentCountParity { even } => {
            return Some(permanent_count_parity(*even));
        }
        TriggerConditionSpec::OpponentControlsMoreLands => {
            return Some(opponent_controls_more_lands());
        }
        TriggerConditionSpec::MatchingPermanentsExist { selector } => {
            return crate::compiler_object_set::condition_program(selector);
        }
        TriggerConditionSpec::AttachedObjectHasRelatedPermanent {
            relation,
            permanent_type,
        } => {
            return Some(
                vizier_content_magic::attached_trigger_programs::related_permanent_exists(
                    relation.runtime_tag(),
                    i64::from(permanent_type.runtime_bit()),
                ),
            );
        }
        _ => return None,
    };
    if let [EffectCondition::ControllerControlsCreaturePowerAtLeast(threshold)] =
        conditions.as_slice()
    {
        return Some(
            vizier_content_magic::controller_creature_power_condition::program(*threshold),
        );
    }
    if conditions.as_slice() == [EffectCondition::VoidCondition] {
        return Some(crate::compiler_void::condition_program());
    }
    if conditions.as_slice() == [EffectCondition::SourceControllerHandEmpty] {
        return Some(crate::compiler_hellbent::condition_program());
    }
    all_source_conditions(conditions)
}

fn opponent_controls_more_lands() -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let players = Register::new(2, ValueType::PlayerSet);
    let battlefield = Register::new(3, ValueType::Region);
    let land_types = Register::new(4, ValueType::Int);
    let all_lands = Register::new(5, ValueType::ObjectSet);
    let your_lands = Register::new(6, ValueType::ObjectSet);
    let your_count = Register::new(7, ValueType::Int);
    let player = Register::new(8, ValueType::Player);
    let is_opponent = Register::new(9, ValueType::Bool);
    let opponent_lands = Register::new(10, ValueType::ObjectSet);
    let opponent_count = Register::new(11, ValueType::Int);
    let holds = Register::new(12, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::StateQuery,
        ]),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ResolveRegion {
                out: battlefield,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: land_types,
                value: i64::from(crate::PermanentType::Land.runtime_bit()),
            },
            Operation::Select {
                out: all_lands,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![battlefield, land_types],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: your_lands,
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: vec![all_lands, controller],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: your_count,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![your_lands],
            },
            Operation::ForEach {
                collection: players,
                item: player,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::Query {
                        out: is_opponent,
                        kind: QueryKind::PlayersAreOpponents,
                        inputs: vec![controller, player],
                    },
                    Operation::If {
                        condition: is_opponent,
                        then_operations: vec![
                            Operation::Select {
                                out: opponent_lands,
                                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                                inputs: vec![all_lands, player],
                                maximum: MAXIMUM_BOUNDED_ITEMS,
                            },
                            Operation::Query {
                                out: opponent_count,
                                kind: QueryKind::ObjectSetSize,
                                inputs: vec![opponent_lands],
                            },
                            Operation::CompareInt {
                                out: holds,
                                left: opponent_count,
                                right: your_count,
                                comparison: vizier_rules::IntegerComparison::GreaterThan,
                            },
                            Operation::If {
                                condition: holds,
                                then_operations: vec![Operation::Return],
                                else_operations: Vec::new(),
                            },
                        ],
                        else_operations: Vec::new(),
                    },
                ],
            },
            Operation::Fail { code: 1 },
        ],
    }
}

fn permanent_count_parity(even: bool) -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let (mut operations, holds) = permanent_count_parity_test(controller, even);
    operations.extend([
        Operation::If {
            condition: holds,
            then_operations: Vec::new(),
            else_operations: vec![Operation::Fail { code: 1 }],
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::RegionQuery,
        ]),
        operations,
    }
}

pub(crate) fn permanent_count_parity_test(
    after: Register,
    even: bool,
) -> (Vec<Operation>, Register) {
    let mut registers = crate::compiler_object_set::RegisterAllocator::after(after);
    let battlefield = registers.next(ValueType::Region);
    let permanents = registers.next(ValueType::ObjectSet);
    let count = registers.next(ValueType::Int);
    let divisor = registers.next(ValueType::Int);
    let half = registers.next(ValueType::Int);
    let doubled = registers.next(ValueType::Int);
    let holds = registers.next(ValueType::Bool);
    (
        vec![
            Operation::ResolveRegion {
                out: battlefield,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::Select {
                out: permanents,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![battlefield],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![permanents],
            },
            Operation::ConstInt {
                out: divisor,
                value: 2,
            },
            Operation::CheckedDivide {
                out: half,
                dividend: count,
                divisor,
                rounding: vizier_rules::IntegerDivisionRounding::Floor,
            },
            Operation::CheckedMultiply {
                out: doubled,
                left: half,
                right: divisor,
            },
            Operation::CompareInt {
                out: holds,
                left: doubled,
                right: count,
                comparison: if even {
                    vizier_rules::IntegerComparison::Equal
                } else {
                    vizier_rules::IntegerComparison::NotEqual
                },
            },
        ],
        holds,
    )
}

pub(super) fn unique_greatest_life_player_exists() -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let players = Register::new(2, ValueType::PlayerSet);
    let leaders = Register::new(3, ValueType::PlayerSet);
    let leader = Register::new(4, ValueType::Player);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection]),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: leaders,
                selector: SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal,
                inputs: vec![players],
                maximum: 1,
            },
            Operation::ForEach {
                collection: leaders,
                item: leader,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::Return],
            },
            Operation::Fail { code: 1 },
        ],
    }
}

fn all_source_conditions(conditions: &[EffectCondition]) -> Option<Program> {
    if conditions == [EffectCondition::ObjectDidNotAttackThisTurn] {
        return Some(vizier_content_magic::source_did_not_attack_condition());
    }
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let mut operations = Vec::new();
    for (index, condition) in conditions.iter().enumerate() {
        let holds = Register::new(
            u16::try_from(index + 2).expect("bounded trigger conditions"),
            ValueType::Bool,
        );
        if let EffectCondition::SourceCounterCountAfterChangeAtLeast {
            counter,
            change: 0,
            threshold,
        } = condition
        {
            let counter_register = Register::new(
                u16::try_from(100 + index * 3).expect("bounded trigger conditions"),
                ValueType::Int,
            );
            let threshold_register = Register::new(
                u16::try_from(101 + index * 3).expect("bounded trigger conditions"),
                ValueType::Int,
            );
            let current_register = Register::new(
                u16::try_from(102 + index * 3).expect("bounded trigger conditions"),
                ValueType::Int,
            );
            let source_target = Register::new(
                u16::try_from(200 + index).expect("bounded trigger conditions"),
                ValueType::Target,
            );
            operations.extend([
                Operation::AsTarget {
                    out: source_target,
                    input: source,
                },
                Operation::ConstInt {
                    out: counter_register,
                    value: counter.runtime_tag(),
                },
                Operation::Query {
                    out: current_register,
                    kind: QueryKind::ObjectCounterCount,
                    inputs: vec![source_target, counter_register],
                },
                Operation::ConstInt {
                    out: threshold_register,
                    value: i64::from(*threshold),
                },
                Operation::CompareInt {
                    out: holds,
                    left: current_register,
                    right: threshold_register,
                    comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
                },
            ]);
            operations.push(Operation::If {
                condition: holds,
                then_operations: Vec::new(),
                else_operations: vec![Operation::Fail { code: 1 }],
            });
            continue;
        }
        if matches!(
            condition,
            EffectCondition::SourceControllerHandSizeAtLeast(_)
        ) {
            operations.extend(crate::compiler_hand_size_condition::operations(
                condition, controller, holds, index,
            )?);
            continue;
        }
        if matches!(condition, EffectCondition::SourcePowerAtLeast(_)) {
            operations.extend(crate::compiler_source_power_condition::operations(
                condition, source, holds, index,
            )?);
            continue;
        }
        if let EffectCondition::ControllerDistinctCreaturePowersAtLeast(minimum) = condition {
            operations.extend(crate::compiler_coven::guard(
                controller,
                u16::try_from(300 + conditions.len() * 3 + index * 3).ok()?,
                *minimum,
                Vec::new(),
                vec![Operation::Fail { code: 1 }],
            )?);
            continue;
        }
        if matches!(condition, EffectCondition::CreaturesDiedThisTurn) {
            operations.extend(crate::compiler_trigger_died_condition::operations(
                index,
                conditions.len(),
                holds,
            )?);
            continue;
        }
        let (query, inverted) = match condition {
            EffectCondition::SourceControllerControlsOwnCommander => (
                Operation::Query {
                    out: holds,
                    kind: QueryKind::PlayerControlsOwnCommander,
                    inputs: vec![controller],
                },
                false,
            ),
            EffectCondition::Not(inner) if **inner == EffectCondition::ObjectIsSuspected => (
                Operation::Query {
                    out: holds,
                    kind: QueryKind::ObjectIsSuspected,
                    inputs: vec![source],
                },
                true,
            ),
            EffectCondition::ObjectIsSuspected => (
                Operation::Query {
                    out: holds,
                    kind: QueryKind::ObjectIsSuspected,
                    inputs: vec![source],
                },
                false,
            ),
            EffectCondition::ObjectCouldAttackThisTurn => (
                Operation::Query {
                    out: holds,
                    kind: QueryKind::ObjectCouldAttackThisTurn,
                    inputs: vec![source],
                },
                false,
            ),
            EffectCondition::ObjectAttackedThisTurn => (
                Operation::Query {
                    out: holds,
                    kind: QueryKind::ObjectAttackedThisTurn,
                    inputs: vec![source],
                },
                false,
            ),
            EffectCondition::ObjectBlockedOrWasBlockedSinceLastUpkeep => (
                Operation::Query {
                    out: holds,
                    kind: QueryKind::ObjectBlockedOrWasBlockedSinceLastUpkeep,
                    inputs: vec![source, controller],
                },
                false,
            ),
            EffectCondition::ObjectDidNotAttackThisTurn => (
                Operation::Query {
                    out: holds,
                    kind: QueryKind::ObjectAttackedThisTurn,
                    inputs: vec![source],
                },
                true,
            ),
            EffectCondition::ObjectDealtDamageToOpponentThisTurn => (
                Operation::Query {
                    out: holds,
                    kind: QueryKind::ObjectDealtDamageToOpponentThisTurn,
                    inputs: vec![source, controller],
                },
                false,
            ),
            EffectCondition::ObjectContinuouslyControlledBySinceTurnStart {
                player: EffectRecipient::AbilityController,
            } => (
                Operation::Query {
                    out: holds,
                    kind: QueryKind::ObjectContinuouslyControlledBySinceTurnStart,
                    inputs: vec![source, controller],
                },
                false,
            ),
            _ => return None,
        };
        operations.push(query);
        let failure = vec![Operation::Fail { code: 1 }];
        let (then_operations, else_operations) = if inverted {
            (failure, Vec::new())
        } else {
            (Vec::new(), failure)
        };
        operations.push(Operation::If {
            condition: holds,
            then_operations,
            else_operations,
        });
    }
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations,
    })
}
