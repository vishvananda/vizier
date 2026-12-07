//! Bind the result of a called coin flip to its win and loss programs.

#[path = "compiler_oracle_grammar_fixed_coin_batch.rs"]
mod fixed_coin_batch;
pub(super) use fixed_coin_batch::fixed_attack_batch;

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{CapturedRuleKind, CombatMembershipKind, ScheduleBoundaryKind, ScheduleStep};

use super::{
    Lowered, activation, damage, first_target, single_announced_target, single_operation,
    single_target, spell_program, target_domain, tokens, unannounced,
};
use crate::ability_spec::{activated_effects, one};
use crate::{
    BinaryBranchKind, EffectDuration, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr,
    NumberVariable, ObjectRelationKind, ObjectSetFilter, ObjectSetSelection,
    RelatedObjectSetSelector, TargetSpec, TargetSpecControllerRelation, TargetSpecPredicate,
    TriggerEventKind,
};

pub(super) fn called_flip(body: &ir::Program) -> Option<(&ir::Program, &ir::Program)> {
    use ir::{CoinOutcome, Condition, Instruction, Operation, PlayerRef};
    let [
        Instruction::Effect {
            operation:
                Operation::FlipCoin {
                    player: PlayerRef::AbilityController,
                    protocol: ir::CoinProtocol::Called,
                },
            result,
        },
        Instruction::If {
            condition:
                Condition::CoinFlip {
                    result: tested,
                    outcome,
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if tested.0 != result.0 {
        return None;
    }
    match outcome {
        CoinOutcome::Won => Some((then, otherwise)),
        CoinOutcome::Lost => Some((otherwise, then)),
        CoinOutcome::Heads | CoinOutcome::Tails => None,
    }
}

fn binary(success: Vec<EffectSpec>, failure: Vec<EffectSpec>) -> EffectSpec {
    EffectSpec::BinaryBranch {
        kind: BinaryBranchKind::Random,
        success,
        failure,
    }
}

pub(super) fn upkeep_trigger(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{EventSpec, Expr, PlayerRef, PlayerSet, Recipients, TurnPoint};

    if !unannounced(announcement)
        || !matches!(
            event,
            EventSpec::Turn {
                players: PlayerSet::One(PlayerRef::AbilityController),
                point: TurnPoint::UpkeepBegins,
            }
        )
    {
        return None;
    }
    let (win, loss) = called_flip(body)?;
    if !win.instructions.is_empty() {
        return None;
    }
    let (Recipients::Players(PlayerSet::One(PlayerRef::AbilityController)), Expr::Constant(amount)) =
        damage::from_source(single_operation(loss)?)?
    else {
        return None;
    };
    if *amount <= 0 {
        return None;
    }
    let trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::SourceController,
        crate::SourceTapCondition::Any,
    );
    let failure = damage_effect(
        NumberExpr::Constant(*amount),
        EffectRecipient::AbilityController,
    );
    Some((
        crate::ability_spec::trigger_ast(trigger, vec![binary(Vec::new(), vec![failure])]),
        "trigger.controller_upkeep_random_binary_outcome",
        "random.binary_outcome",
    ))
}

pub(super) fn combat_trigger(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Change, EventSpec, Instruction::Effect, KeywordAction, ObjectEvent, ObjectFilter,
        ObjectRef::Source, ObjectSet::One, Operation, PlayerRef, PlayerSet, RuleChange,
    };
    let EventSpec::Object {
        event,
        objects: ObjectFilter::SameObject(Source),
    } = event
    else {
        return None;
    };
    let (event, syntax) = match event {
        ObjectEvent::Attacks => (
            TriggerEventKind::AttackersDeclared,
            "trigger.source_attacks_random_binary_outcome",
        ),
        ObjectEvent::Blocks => (
            TriggerEventKind::BecomesBlocking,
            "trigger.source_blocks_random_binary_outcome",
        ),
        _ => return None,
    };
    let (win, loss) = called_flip(body)?;
    if !unannounced(announcement) || !win.instructions.is_empty() {
        return None;
    }
    let [
        Effect {
            operation: removal, ..
        },
        Effect {
            operation: followup,
            ..
        },
    ] = loss.instructions.as_slice()
    else {
        return None;
    };
    let Operation::Keyword {
        actor: PlayerSet::One(PlayerRef::AbilityController),
        action,
    } = removal
    else {
        return None;
    };
    let recipient = EffectRecipient::Source;
    let remove = EffectSpec::ChangeCombatMembership {
        kind: CombatMembershipKind::Remove,
        selection: ObjectSetSelection::Single(recipient),
    };
    let effects = match (event, action, followup) {
        (
            _,
            KeywordAction::RemoveFromCombat { object: Source },
            Operation::SetTapped {
                objects: One(Source),
                tapped: true,
            },
        ) => vec![
            remove,
            EffectSpec::SetTapped {
                tapped: true,
                recipient,
            },
        ],
        (
            TriggerEventKind::BecomesBlocking,
            KeywordAction::RemoveFromCombatUnblocking { object: Source },
            Operation::CreateContinuousEffect {
                source: Source,
                affected: ir::EffectSubjects::Objects(One(Source)),
                duration: ir::Duration::EndOfTurn,
                evaluation: ir::EffectEvaluation::LiveObjects,
                changes,
            },
        ) if matches!(
            changes.as_slice(),
            [Change::Rule(RuleChange::Prohibit(ir::ObjectAction::Block(
                ObjectFilter::Any
            )))]
        ) =>
        {
            vec![
                remove,
                EffectSpec::CreateRuleEffect {
                    rule: CapturedRuleKind::CantBlock,
                    recipient,
                    duration: EffectDuration::UntilEndOfTurn,
                },
                EffectSpec::ChangeCombatMembership {
                    kind: CombatMembershipKind::BecomeUnblocked,
                    selection: ObjectSetSelection::Related(RelatedObjectSetSelector {
                        subject: recipient,
                        relation: ObjectRelationKind::CombatOpponent,
                        filters: vec![ObjectSetFilter::BlockedOnlyByThisCombat {
                            blocker: recipient,
                        }],
                    }),
                },
            ]
        }
        _ => return None,
    };
    Some(crate::compiler_random::source_combat_trigger(
        event,
        syntax,
        binary(Vec::new(), effects),
    ))
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if let Some(lowered) = delayed_sacrifice(cost, limits, announcement, body) {
        return Some(lowered);
    }
    let (win, loss) = called_flip(body)?;
    let (win, loss) = (single_operation(win)?, single_operation(loss)?);
    let (targets, success, failure) = if unannounced(announcement) {
        let effect = tokens::one_defined_creature(win)?;
        let (
            ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            ir::Expr::Constant(amount),
        ) = damage::from_source(loss)?
        else {
            return None;
        };
        if *amount <= 0 {
            return None;
        }
        (
            Vec::new(),
            effect,
            damage_effect(
                NumberExpr::Constant(*amount),
                EffectRecipient::AbilityController,
            ),
        )
    } else if let Some(target) = named_source_counter_target(announcement, win, loss) {
        (
            vec![target],
            EffectSpec::Primitive(EffectPrimitive::Draw {
                count: NumberExpr::Constant(1),
                recipient: EffectRecipient::AbilityController,
            }),
            EffectSpec::CounterTarget(crate::EffectRecipient::Target),
        )
    } else if let Some(targets) = damage_count_targets(announcement, win, loss) {
        let amount = NumberExpr::Variable(NumberVariable::Star);
        (
            targets,
            damage_effect(amount.clone(), EffectRecipient::Target),
            damage_effect(amount, EffectRecipient::AbilityController),
        )
    } else {
        let target = spell_program::creature_filter(single_target(announcement)?)?;
        (vec![one(target)], pump(win)?, pump(loss)?)
    };
    Some((
        activated_effects(
            activation::fixed_activation(cost, limits)?,
            targets,
            vec![binary(vec![success], vec![failure])],
            None,
        ),
        "activated.random_binary_outcome",
        "random.binary_outcome",
    ))
}

fn named_source_counter_target(
    announcement: &ir::Announcement,
    win: &ir::Operation,
    loss: &ir::Operation,
) -> Option<TargetSpec> {
    use ir::{
        Expr::Constant, ObjectFilter as Filter, ObjectRef::Source, Operation,
        PlayerRef::AbilityController, PlayerSet::One,
    };
    let target = single_target(announcement)?;
    if !target_domain(target, &ir::ObjectKind::Spell, ir::EventZone::Stack)
        || !matches!(
            win,
            Operation::Draw {
                players: One(AbilityController),
                amount: Constant(1)
            }
        )
    {
        return None;
    }
    let Operation::Counter {
        objects,
        destination: ir::MovementDestination::OwnersGraveyard(arrival),
        destination_when: None,
    } = loss
    else {
        return None;
    };
    if !first_target(objects) || !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return None;
    }
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    let [
        Filter::CardType(CardType::Artifact),
        Filter::Not(excluded),
        Filter::ControlledBy(One(AbilityController)),
    ] = filters.as_slice()
    else {
        return None;
    };
    let Filter::TargetedBy(ability) = excluded.as_ref() else {
        return None;
    };
    let Filter::AbilityOf(sources) = ability.as_ref() else {
        return None;
    };
    let Filter::AllOf(predicates) = sources.as_ref() else {
        return None;
    };
    let [
        Filter::CardType(CardType::Creature),
        Filter::Name(name),
        Filter::Not(other),
    ] = predicates.as_slice()
    else {
        return None;
    };
    if !matches!(other.as_ref(), Filter::SameObject(Source)) || name.is_empty() || name.len() > 180
    {
        return None;
    }
    Some(crate::compiler_random::named_artifact_target(name))
}

fn pump(operation: &ir::Operation) -> Option<EffectSpec> {
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
        changes,
    } = operation
    else {
        return None;
    };
    let [
        ir::Change::Pump {
            power: ir::Expr::Constant(power),
            toughness: ir::Expr::Constant(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    first_target(objects).then_some(EffectSpec::Pump {
        power: NumberExpr::Constant(*power),
        toughness: NumberExpr::Constant(*toughness),
        recipient: EffectRecipient::Target,
    })
}

fn damage_effect(amount: NumberExpr, recipient: EffectRecipient) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::DealDamage {
        kind: (),
        amount,
        recipient,
    })
}

fn damage_count_targets(
    announcement: &ir::Announcement,
    win: &ir::Operation,
    loss: &ir::Operation,
) -> Option<Vec<TargetSpec>> {
    use ir::{Expr, PlayerRef, PlayerSet, Recipients, TargetSlot};
    let (win_recipients @ Recipients::Targets(TargetSlot(0)), Expr::CountObjects(win_objects)) =
        damage::from_source(win)?
    else {
        return None;
    };
    let predicate = damage::target(single_announced_target(announcement)?, win_recipients)?;
    if predicate != TargetSpecPredicate::OpponentPlayerOrPlaneswalker {
        return None;
    }
    let (
        Recipients::Players(PlayerSet::One(PlayerRef::AbilityController)),
        Expr::CountObjects(loss_objects),
    ) = damage::from_source(loss)?
    else {
        return None;
    };
    if !matches!(
        counted_creatures_controller(win_objects)?,
        PlayerRef::AbilityController
    ) || !matches!(counted_creatures_controller(loss_objects)?, PlayerRef::PlayerOrControllerOf(recipients)
            if matches!(recipients.as_ref(), Recipients::Targets(TargetSlot(0))))
    {
        return None;
    }
    Some(vec![one(predicate)])
}

fn counted_creatures_controller(objects: &ir::ObjectSet) -> Option<&ir::PlayerRef> {
    use ir::{ObjectFilter as Filter, ObjectKind, ObjectSet, PlayerSet};
    let ObjectSet::Zone {
        kind: ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: Filter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    match filters.as_slice() {
        [
            Filter::CardType(CardType::Creature),
            Filter::ControlledBy(PlayerSet::One(player)),
        ]
        | [
            Filter::ControlledBy(PlayerSet::One(player)),
            Filter::CardType(CardType::Creature),
        ] => Some(player),
        _ => None,
    }
}

fn delayed_sacrifice(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Instruction::Effect, ObjectFilter as Filter, Operation, PlayerRef, PlayerSet};
    let [
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ir::ObjectRef::Source,
                    affected: ir::EffectSubjects::Objects(objects),
                    duration: ir::Duration::EndOfTurn,
                    evaluation: ir::EffectEvaluation::Snapshot,
                    changes,
                },
            ..
        },
        Effect {
            operation:
                Operation::CreateDelayedTrigger {
                    event,
                    body: delayed,
                    intervening_if: None,
                    start: ir::DelayedStart::Immediately,
                    expires: None,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(
        event.as_ref(),
        ir::EventSpec::Turn {
            point: ir::TurnPoint::EndStepBegins,
            players: PlayerSet::All,
        }
    ) || !first_target(objects)
    {
        return None;
    }
    let [ir::Change::GrantKeyword(ir::Keyword::Flying)] = changes.as_slice() else {
        return None;
    };
    let (win, loss) = called_flip(delayed)?;
    let Operation::Sacrifice {
        players: PlayerSet::One(PlayerRef::AbilityController),
        objects,
        choose: None,
    } = single_operation(loss)?
    else {
        return None;
    };
    if !win.instructions.is_empty() || !first_target(objects) {
        return None;
    }
    let target = single_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    let [
        Filter::CardType(CardType::Creature),
        Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
        Filter::Property {
            property: ir::Property::Toughness,
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::LessOrEqual,
                    value: ir::Expr::Constant(maximum),
                },
        },
    ] = filters.as_slice()
    else {
        return None;
    };
    Some((
        activated_effects(
            activation::fixed_activation(cost, limits)?,
            vec![one(TargetSpecPredicate::CreatureToughnessAtMost {
                maximum: *maximum,
                controller: TargetSpecControllerRelation::SourceController,
            })],
            vec![
                EffectSpec::GrantKeyword {
                    keyword: crate::GrantedKeyword::Flying,
                    recipient: EffectRecipient::Target,
                },
                EffectSpec::ScheduleEffect {
                    unless_paid: None,
                    boundary: ScheduleBoundaryKind::any(ScheduleStep::End),
                    effect: crate::ScheduledPayload::Resolve(Box::new(
                        crate::compiler_activated_random_sacrifice::random_target_sacrifice_effect(
                        ),
                    )),
                },
            ],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.grant_flying_and_random_sacrifice_next_end_step",
        "continuous.grant_flying_and_delayed_random_sacrifice",
    ))
}
