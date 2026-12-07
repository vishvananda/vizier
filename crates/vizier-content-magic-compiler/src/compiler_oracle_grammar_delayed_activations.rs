//! Activations that bind a delayed program to their source or announced target.

use oracle_ir_grammar::model::{
    ir::{self, EffectSubjects, Instruction::Effect, ObjectRef, ObjectSet, Operation},
    mtg_types::CardType,
};
use vizier_rules::{ScheduleBoundaryKind, ScheduleStep};

use crate::ability_spec::{activated_effects, one};
use crate::{
    ActivationSpec, ActivationTiming, EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword,
    NumberExpr, TargetSpecControllerRelation, TargetSpecPredicate,
};

use super::{
    Lowered, activation, base_activation_limits, damage,
    delayed_events::{next_end_step, turn_step_payload, turn_step_program},
    first_target, prevention, single_announced_target, single_operation, target_domain, tokens,
    unannounced, unrestricted_activation,
};

#[path = "compiler_oracle_grammar_departure_activations.rs"]
mod departure;

const END_STEP: ScheduleBoundaryKind = ScheduleBoundaryKind::any(ScheduleStep::End);

pub(super) fn lower(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if let Some(lowered) =
        super::chosen_landwalk::activation_with_return(cost, limits, announcement, body)
    {
        return Some(lowered);
    }
    if let Some(lowered) = departure::mutual_sacrifice(cost, limits, announcement, body) {
        return Some(lowered);
    }
    if let Some(lowered) = paid_attack_requirement(cost, limits, announcement, body) {
        return Some(lowered);
    }
    if let Some(lowered) = exile_top_until_own_end(cost, limits, announcement, body) {
        return Some(lowered);
    }
    if let Some(lowered) =
        super::payment_combat::delayed_unblocked(cost, limits, announcement, body)
    {
        return Some(lowered);
    }
    if unannounced(announcement)
        && unrestricted_activation(limits)
        && let Some(lowered) =
            single_operation(body).and_then(|operation| spell_cast_counter(cost, limits, operation))
    {
        return Some(lowered);
    }
    if unannounced(announcement)
        && unrestricted_activation(limits)
        && let Some(token) = single_operation(body)
            .and_then(next_end_step)
            .and_then(single_operation)
            .and_then(tokens::one_defined_creature)
    {
        return Some((
            activated_effects(
                activation::fixed_activation(cost, limits)?,
                Vec::new(),
                vec![EffectSpec::ScheduleEffect {
                    boundary: END_STEP,
                    unless_paid: None,
                    effect: crate::ScheduledPayload::Resolve(Box::new(token)),
                }],
                None,
            ),
            "activated.create_defined_token",
            "turn.schedule_typed_effect",
        ));
    }

    let [
        Effect {
            operation: immediate,
            ..
        },
        Effect {
            operation: delayed, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if super::spell_program::next_upkeep_draw(delayed) {
        return inspect_then_draw(cost, limits, announcement, immediate);
    }
    if let Some(lowered) = departure::lower(cost, limits, announcement, immediate, delayed) {
        return Some(lowered);
    }
    if let Some((boundary, operation)) = source_schedule_payload(delayed)
        && let Some(lowered) =
            source_schedule(cost, limits, announcement, immediate, operation, boundary)
    {
        return Some(lowered);
    }
    let (point, delayed) = turn_step_payload(delayed)?;
    match point {
        ir::TurnPoint::CombatEnds => {
            return unblockable_then_destroy(
                cost,
                limits,
                announcement,
                immediate,
                single_operation(delayed)?,
            );
        }
        ir::TurnPoint::EndStepBegins => {}
        _ => return None,
    }
    if let Some(lowered) = attack_requirement(cost, limits, announcement, immediate, delayed) {
        return Some(lowered);
    }
    let scheduled = single_operation(delayed)?;
    target_schedule(cost, limits, announcement, immediate, scheduled)
        .or_else(|| source_pump_then_sacrifice(cost, limits, announcement, immediate, scheduled))
}

fn exile_top_until_own_end(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        EventSpec, MovementDestination, ObjectPhase, PlayerRef::AbilityController, PlayerSet,
    };
    let [
        Effect {
            operation:
                Operation::Move {
                    objects,
                    destination:
                        MovementDestination::Exile {
                            visibility: ir::ExileVisibility::FaceDown,
                            arrival,
                        },
                    qualifiers,
                },
            result: exiled,
        },
        Effect {
            operation:
                Operation::CreateDelayedTrigger {
                    start: ir::DelayedStart::Immediately,
                    event,
                    intervening_if: None,
                    expires: None,
                    body,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !unannounced(announcement)
        || !unrestricted_activation(limits)
        || !matches!(cost.parts.as_slice(), [ir::CostPart::Life(ir::Expr::Constant(amount))] if *amount > 0)
        || super::library_inspection::controller_top_count(objects) != Some(1)
        || !arrival.states.is_empty()
        || !arrival.counters.is_empty()
        || !qualifiers.is_empty()
        || !matches!(
            event.as_ref(),
            EventSpec::Turn {
                players: PlayerSet::One(AbilityController),
                point: ir::TurnPoint::EndStepBegins,
            }
        )
    {
        return None;
    }
    let Operation::Move {
        objects:
            ObjectSet::InZone {
                zone: ir::EventZone::Exile,
                objects,
            },
        destination: MovementDestination::OwnersHand(arrival),
        qualifiers,
    } = single_operation(body)?
    else {
        return None;
    };
    if !matches!(objects.as_ref(), ObjectSet::One(ObjectRef::Result {
        result, index: 0, phase: ObjectPhase::After,
    }) if result.0 == exiled.0)
        || !arrival.states.is_empty()
        || !arrival.counters.is_empty()
        || !qualifiers.is_empty()
    {
        return None;
    }
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    Some(
        crate::compiler_activated::exile_top_face_down_until_next_end(
            activation,
            additional.into_iter().collect(),
        ),
    )
}

fn spell_cast_counter(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    operation: &Operation,
) -> Option<Lowered> {
    let Operation::CreateTrigger {
        event,
        duration: ir::Duration::EndOfTurn,
        once: false,
        intervening_if: None,
        announcement,
        body,
    } = operation
    else {
        return None;
    };
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        spells,
    } = event.as_ref()
    else {
        return None;
    };
    if !unannounced(announcement) {
        return None;
    }
    let (ObjectSet::One(ObjectRef::Source), counter, 1) =
        super::counters::placement(single_operation(body)?)?
    else {
        return None;
    };
    let filter = match spells {
        ir::ObjectFilter::Color(color) => TargetSpecPredicate::SpellColor(super::color(color)?),
        ir::ObjectFilter::CardType(kind) => {
            TargetSpecPredicate::SpellType(super::target_move::permanent_type(kind)?)
        }
        _ => return None,
    };
    let activation = activation::fixed_activation(cost, limits)?;
    if activation.source_disposition.leaves_battlefield() {
        return None;
    }
    Some(crate::compiler_source_counters::delayed_spell_cast_counter(
        activation, filter, counter,
    ))
}

fn source_pump_then_sacrifice(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    immediate: &Operation,
    delayed: &Operation,
) -> Option<Lowered> {
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
        changes,
        duration: ir::Duration::Indefinite,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = immediate
    else {
        return None;
    };
    let [
        ir::Change::Pump {
            power: ir::Expr::Constant(power),
            toughness: ir::Expr::Constant(toughness),
        },
        ir::Change::GrantKeyword(keyword),
    ] = changes.as_slice()
    else {
        return None;
    };
    if !unannounced(announcement)
        || !matches!(delayed, Operation::Sacrifice {
        objects: ObjectSet::One(ObjectRef::Source),
        players: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object)),
        choose: None,
    } if matches!(object.as_ref(), ObjectRef::Source))
    {
        return None;
    }
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    Some(
        crate::compiler_activated_snow::source_pump_keyword_then_sacrifice(
            activation,
            additional.into_iter().collect(),
            *power,
            *toughness,
            super::super::keywords::granted_flag(keyword)?,
        ),
    )
}

fn source_schedule_payload(operation: &Operation) -> Option<(ScheduleBoundaryKind, &Operation)> {
    let (point, players, body) = turn_step_program(operation)?;
    let step = match point {
        ir::TurnPoint::DrawStepBegins => ScheduleStep::Draw,
        ir::TurnPoint::CombatEnds => ScheduleStep::EndOfCombat,
        ir::TurnPoint::EndStepBegins => ScheduleStep::End,
        _ => return None,
    };
    let player = match players {
        ir::PlayerSet::All => None,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController) => {
            Some(vizier_rules::DurationPlayer::EffectController)
        }
        _ => return None,
    };
    Some((
        ScheduleBoundaryKind { step, player },
        single_operation(body)?,
    ))
}

fn source_schedule(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    immediate: &Operation,
    delayed: &Operation,
    boundary: ScheduleBoundaryKind,
) -> Option<Lowered> {
    use ir::{Condition, ObjectFilter, ObjectState};
    let effect =
        if let Some((recipients, ir::Expr::Constant(amount))) = damage::from_source(immediate) {
            (*amount > 0
                && damage::target(single_announced_target(announcement)?, recipients)?
                    == TargetSpecPredicate::Any)
                .then_some(())?;
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Constant(*amount),
                recipient: EffectRecipient::Target,
            })
        } else {
            prevention::next_damage_to_any_target(announcement, immediate)?
        };
    let scheduled = match delayed {
        Operation::Destroy {
            objects: ObjectSet::One(ObjectRef::Source),
            regeneration: true,
        } => EffectSpec::ScheduleEffect {
            boundary,
            unless_paid: None,
            effect: crate::ScheduledPayload::CapturedObject {
                subject: crate::EffectRecipient::Source,
                action: crate::ScheduledObjectAction::Destroy { condition: None },
            },
        },
        Operation::Move {
            objects: ObjectSet::One(ObjectRef::Source),
            destination: ir::MovementDestination::OwnersHand(arrival),
            qualifiers,
        } if qualifiers.is_empty() && arrival.counters.is_empty() && arrival.states.is_empty() => {
            EffectSpec::ScheduleEffect {
                boundary,
                unless_paid: None,
                effect: crate::ScheduledPayload::CapturedObject {
                    subject: crate::EffectRecipient::Source,
                    action: crate::ScheduledObjectAction::Move(
                        crate::ZoneMoveDestination::OwnerHand,
                    ),
                },
            }
        }
        _ => return None,
    };
    let mut limits = limits.clone();
    let controlled = match limits.condition.as_ref() {
        None => false,
        Some(Condition::ObjectMatches {
            object: ObjectRef::Source,
            filter: ObjectFilter::State(ObjectState::ControlledSinceMostRecentTurn),
        }) if !limits.sorcery => true,
        _ => return None,
    };
    limits.condition = None;
    (base_activation_limits(&limits, limits.sorcery) && limits.modifiers.is_empty())
        .then_some(())?;
    let mut activation = activation::fixed_activation(cost, &limits)?;
    if activation.source_disposition.leaves_battlefield() {
        return None;
    }
    if controlled {
        activation.timing = ActivationTiming::ContinuouslyControlledSinceTurnStart;
    }
    Some(
        crate::compiler_activated::schedule::ordered_source_schedule(
            activation,
            Vec::new(),
            vec![effect, scheduled],
        ),
    )
}

fn fixed_unrestricted(cost: &ir::Cost, limits: &ir::ActivationLimits) -> Option<ActivationSpec> {
    unrestricted_activation(limits).then_some(())?;
    activation::fixed_activation(cost, limits)
}

fn inspect_then_draw(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    immediate: &Operation,
) -> Option<Lowered> {
    use ir::{Count, EventZone, Expr, ObjectFilter, ObjectKind, PlayerRef, PlayerSet, ZoneScope};
    use ir::{SelectionChooser, SelectionStep, TargetKind};
    if let Some((targets, inspection)) =
        super::library_inspection::private_inspection::effect(announcement, immediate)
    {
        return crate::compiler_activated::schedule::append_delayed_draw(activated_effects(
            fixed_unrestricted(cost, limits)?,
            targets,
            vec![EffectSpec::Inspect(inspection)],
            None,
        ));
    }
    let target = single_announced_target(announcement)?;
    if !matches!(
        (&target.kind, &target.filter, &target.players),
        (TargetKind::Player, ObjectFilter::Any, Some(PlayerSet::All))
    ) {
        return None;
    }
    let Operation::WithSelections { steps, action } = immediate else {
        return None;
    };
    let [
        SelectionStep {
            binding,
            chooser: SelectionChooser::Chance,
            objects:
                ObjectSet::Zone {
                    kind: ObjectKind::Card,
                    scope:
                        ZoneScope::Players {
                            zone: EventZone::Hand,
                            players: PlayerSet::One(player),
                        },
                    filter: ObjectFilter::Any,
                },
            count: Count::AsManyAsCan(Expr::Constant(1)),
            constraints,
        },
    ] = steps.as_slice()
    else {
        return None;
    };
    if !constraints.is_empty()
        || !matches!(
            player,
            PlayerRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }
        )
        || !matches!(action.as_ref(), Operation::LookAt {
            player: PlayerRef::AbilityController, objects: ObjectSet::Prepared(selected),
        } if selected.0 == binding.0)
    {
        return None;
    }
    crate::compiler_activated::schedule::append_delayed_draw(activated_effects(
        fixed_unrestricted(cost, limits)?,
        vec![one(TargetSpecPredicate::Player)],
        vec![EffectSpec::Inspect(crate::InspectionSubject::TargetHand {
            random_card: true,
        })],
        None,
    ))
}

fn target_schedule(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    immediate: &Operation,
    delayed: &Operation,
) -> Option<Lowered> {
    let target = permanent_target(announcement)?;
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = immediate
    else {
        return None;
    };
    if !first_target(objects) {
        return None;
    }
    if let (
        [ir::Change::GrantKeyword(keyword)],
        Operation::Sacrifice {
            objects,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            choose: None,
        },
    ) = (changes.as_slice(), delayed)
        && first_target(objects)
    {
        return Some(
            crate::compiler_delayed_keyword::target_keyword_and_sacrifice(
                fixed_unrestricted(cost, limits)?,
                creature_predicate(&target.filter)?,
                super::super::keywords::granted_flag(keyword)?,
            ),
        );
    }
    let (target, effect, removal, syntax, mechanic) = match (changes.as_slice(), delayed) {
        (
            [
                ir::Change::Pump {
                    power: ir::Expr::Constant(power),
                    toughness: ir::Expr::Constant(toughness),
                },
            ],
            Operation::Sacrifice {
                objects,
                players: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(player)),
                choose: None,
            },
        ) if first_target(objects) && target_ref(player) => (
            creature_predicate(&target.filter)?,
            EffectSpec::Pump {
                power: NumberExpr::Constant(*power),
                toughness: NumberExpr::Constant(*toughness),
                recipient: EffectRecipient::Target,
            },
            crate::ScheduledObjectAction::SacrificeByObjectController,
            "activated.target_pump_and_sacrifice_next_end_step",
            "continuous.target_pump_and_delayed_sacrifice",
        ),
        (
            [ir::Change::GrantKeyword(ir::Keyword::Flying)],
            Operation::Destroy {
                objects,
                regeneration: true,
            },
        ) if first_target(objects) => (
            relative_toughness_target(&target.filter)?,
            EffectSpec::GrantKeyword {
                keyword: GrantedKeyword::Flying,
                recipient: EffectRecipient::Target,
            },
            crate::ScheduledObjectAction::Destroy { condition: None },
            "activated.grant_keyword_and_destroy_next_end_step",
            "continuous.grant_keyword_and_delayed_destroy",
        ),
        _ => return None,
    };
    Some((
        activated_effects(
            fixed_unrestricted(cost, limits)?,
            vec![one(target)],
            vec![
                effect,
                EffectSpec::ScheduleEffect {
                    boundary: END_STEP,
                    unless_paid: None,
                    effect: crate::ScheduledPayload::CapturedObject {
                        subject: crate::EffectRecipient::Target,
                        action: removal,
                    },
                },
            ],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        syntax,
        mechanic,
    ))
}

fn target_ref(object: &ObjectRef) -> bool {
    matches!(
        object,
        ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    )
}

fn unblockable_then_destroy(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    immediate: &Operation,
    delayed: &Operation,
) -> Option<Lowered> {
    use ir::{ObjectAction, ObjectFilter as Filter, RuleChange};

    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(affected),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::LiveObjects,
    } = immediate
    else {
        return None;
    };
    if !first_target(affected)
        || !matches!(
            changes.as_slice(),
            [ir::Change::Rule(RuleChange::Prohibit(
                ObjectAction::BeBlocked(Filter::Any)
            )),]
        )
    {
        return None;
    }
    let Operation::Destroy {
        objects,
        regeneration: true,
    } = delayed
    else {
        return None;
    };
    let destroys_source = match objects {
        ObjectSet::One(object) if target_ref(object) => false,
        ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: Filter::AnyOf(filters),
        } if matches!(filters.as_slice(), [
            Filter::SameObject(ObjectRef::Source), Filter::SameObject(object),
        ] | [
            Filter::SameObject(object), Filter::SameObject(ObjectRef::Source),
        ] if target_ref(object)) =>
        {
            true
        }
        _ => return None,
    };
    let target = creature_predicate(&permanent_target(announcement)?.filter)?;
    unrestricted_activation(limits).then_some(())?;
    matches!(
        cost.parts.as_slice(),
        [ir::CostPart::Mana(_), ir::CostPart::TapSymbol]
    )
    .then_some(())?;
    let activation = activation::fixed_activation(cost, limits)?;
    Some(crate::compiler_ice_combat::target_unblockable_then_destroy(
        activation,
        target,
        destroys_source,
    ))
}

fn permanent_target(announcement: &ir::Announcement) -> Option<&ir::TargetSpec> {
    let target = single_announced_target(announcement)?;
    (target.players.is_none()
        && target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        ))
    .then_some(target)
}

fn creature_predicate(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    if activation::controlled_creatures(filter) {
        Some(crate::compiler_clause_parts::creature_characteristics(
            Vec::new(),
            TargetSpecControllerRelation::SourceController,
        ))
    } else if matches!(filter, ir::ObjectFilter::CardType(CardType::Creature)) {
        Some(super::creature_target())
    } else {
        None
    }
}

fn relative_toughness_target(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    use ir::{Expr, ObjectFilter, PlayerRef, PlayerSet, Property};
    let ObjectFilter::AllOf(filters) = filter else {
        return None;
    };
    if filters.len() != 3
        || !filters
            .iter()
            .any(|f| matches!(f, ObjectFilter::CardType(CardType::Creature)))
        || !filters.iter().any(|f| {
            matches!(
                f,
                ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        })
        || !filters.iter().any(|f| {
            matches!(
                f,
                ObjectFilter::Property {
                    property: Property::Toughness,
                    test: ir::NumberTest::Compare {
                        comparison: ir::Comparison::Less,
                        value: Expr::ObjectProperty {
                            object: ObjectRef::Source,
                            property: Property::Power,
                            information: ir::Information::CurrentOrLastKnown,
                        },
                    },
                }
            )
        })
    {
        return None;
    }
    let mut predicate = crate::compiler_clause_parts::creature_characteristics(
        Vec::new(),
        TargetSpecControllerRelation::SourceController,
    );
    let TargetSpecPredicate::PermanentCharacteristics { comparisons, .. } = &mut predicate else {
        return None;
    };
    comparisons.push(crate::TargetSpecCharacteristicComparison {
        target: crate::TargetSpecCharacteristic::Toughness,
        comparison: crate::TargetSpecComparison::LessThan,
        source: crate::TargetSpecCharacteristic::Power,
    });
    Some(predicate)
}

fn attack_requirement(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    immediate: &Operation,
    delayed: &ir::Program,
) -> Option<Lowered> {
    let activation = attack_requirement_activation(cost, limits, announcement, immediate, delayed)?;
    Some(crate::compiler_attack_requirement::target_attack_or_destroy(activation))
}

fn paid_attack_requirement(
    activation_cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let (
        ir::PlayerRef::ControllerOf(payer),
        cost,
        crate::ResolutionPaymentOutcome::Declined,
        branch,
    ) = super::payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    let [
        ir::CostPart::ManaWithX {
            mana,
            x:
                Some(ir::Expr::ObjectProperty {
                    object,
                    property: ir::Property::ManaValue,
                    information: ir::Information::CurrentOrLastKnown,
                }),
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    if !target_ref(payer) || !target_ref(object) || !matches!(mana.as_slice(), [ir::ManaSymbol::X])
    {
        return None;
    }
    let [
        Effect {
            operation: immediate,
            ..
        },
        Effect {
            operation: delayed, ..
        },
    ] = branch.instructions.as_slice()
    else {
        return None;
    };
    let activation = attack_requirement_activation(
        activation_cost,
        limits,
        announcement,
        immediate,
        next_end_step(delayed)?,
    )?;
    // A legal target is still controlled by the active player when the cost is offered.
    if activation.timing != ActivationTiming::BeforeAttackers {
        return None;
    }
    Some(crate::compiler_attack_requirement::target_attack_or_destroy_unless_paid(activation))
}

fn attack_requirement_activation(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    immediate: &Operation,
    delayed: &ir::Program,
) -> Option<ActivationSpec> {
    use ir::{ObjectAction, RequirementAmount, RuleChange};
    let timing = attack_timing(limits.condition.as_ref()?)?;
    let mut limits = limits.clone();
    limits.condition = None;
    let mut activation = fixed_unrestricted(cost, &limits)?;
    if !active_player_nonwall(&permanent_target(announcement)?.filter)
        || activation.source_disposition.leaves_battlefield()
        || !delayed_attack_history(delayed)
    {
        return None;
    }
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::LiveObjects,
    } = immediate
    else {
        return None;
    };
    if !first_target(objects)
        || !matches!(
            changes.as_slice(),
            [ir::Change::Rule(RuleChange::RequireCombat {
                action: ObjectAction::Attack(ir::AttackDefenders::Any),
                amount: RequirementAmount::AtLeast(ir::Expr::Constant(1)),
            })]
        )
    {
        return None;
    }
    activation.timing = timing;
    Some(activation)
}

fn attack_timing(condition: &ir::Condition) -> Option<ActivationTiming> {
    use ir::{Condition, PlayerRef, PlayerSet, TurnWindow};
    match condition {
        Condition::Window(TurnWindow::BeforeAttackersDeclared) => {
            Some(ActivationTiming::BeforeAttackers)
        }
        Condition::AllOf(parts) => {
            let ([
                Condition::Window(TurnWindow::BeforeAttackersDeclared),
                opponent,
            ]
            | [
                opponent,
                Condition::Window(TurnWindow::BeforeAttackersDeclared),
            ]) = parts.as_slice()
            else {
                return None;
            };
            let Condition::ExistsPlayer {
                players: PlayerSet::OpponentsOf(PlayerRef::AbilityController),
                binding,
                condition,
            } = opponent
            else {
                return None;
            };
            matches!(condition.as_ref(), Condition::PlayerIsActive(PlayerRef::Bound(player))
                if player.0 == binding.0)
            .then_some(ActivationTiming::OpponentTurnBeforeAttackers)
        }
        _ => None,
    }
}

fn active_player_nonwall(filter: &ir::ObjectFilter) -> bool {
    use ir::{ObjectFilter as Filter, ObjectState, PlayerRef, PlayerSet};
    use oracle_ir_grammar::model::mtg_types::SubType;
    matches!(filter, Filter::AllOf(filters) if filters.len() == 4
        && filters.iter().any(|f| matches!(f, Filter::CardType(CardType::Creature)))
        && filters.iter().any(|f| matches!(f, Filter::State(ObjectState::ControlledSinceTurnBegan)))
        && filters.iter().any(|f| matches!(f, Filter::ControlledBy(PlayerSet::One(PlayerRef::Active))))
        && filters.iter().any(|f| matches!(f, Filter::Not(excluded)
            if matches!(excluded.as_ref(), Filter::Subtype(SubType::Wall)))))
}

fn delayed_attack_history(program: &ir::Program) -> bool {
    use ir::{Condition, EventSpec, Expr, ObjectEvent, ObjectFilter as Filter};
    let [
        ir::Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object,
                    filter: Filter::Condition(condition),
                },
            then,
            otherwise,
        },
    ] = program.instructions.as_slice()
    else {
        return false;
    };
    let Condition::Not(condition) = condition.as_ref() else {
        return false;
    };
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event,
                measure: ir::HistoryMeasure::Occurrences,
                window: ir::HistoryWindow::ThisTurn,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = condition.as_ref()
    else {
        return false;
    };
    target_ref(object)
        && otherwise.instructions.is_empty()
        && matches!(
            event.as_ref(),
            EventSpec::Object {
                event: ObjectEvent::Attacks,
                objects: Filter::SameObject(ObjectRef::Candidate)
            }
        )
        && matches!(single_operation(then), Some(Operation::Destroy { objects, regeneration: true })
            if first_target(objects))
}

#[cfg(test)]
mod tests {
    use super::super::super::{OracleGrammarCompiler, Outcome};
    use super::*;
    use oracle_ir_grammar::{export, model::value};
    use vizier_rules::DurationPlayer;

    #[test]
    fn source_schedule_uses_the_step_and_player_in_the_oracle_ast() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000197",
            "name": "Generic Schedule",
            "layout": "normal",
            "type_line": "Artifact",
            "oracle_text": "{0}: This artifact deals 1 damage to any target. Destroy this artifact at the beginning of the next end step.",
        });
        let faces = export::scryfall(&[source]).unwrap();
        let grammar = OracleGrammarCompiler::shared().unwrap();
        let parsed: Outcome = value::from_value(export::outcome(&grammar.0, &faces[0])).unwrap();
        let [
            ir::Ability::Activated {
                cost,
                limits,
                announcement,
                body,
                ..
            },
        ] = parsed.unique_card().unwrap().abilities.as_slice()
        else {
            panic!("one source activation");
        };

        for (point, step) in [
            (ir::TurnPoint::DrawStepBegins, ScheduleStep::Draw),
            (ir::TurnPoint::CombatEnds, ScheduleStep::EndOfCombat),
            (ir::TurnPoint::EndStepBegins, ScheduleStep::End),
        ] {
            for (players, player) in [
                (ir::PlayerSet::All, None),
                (
                    ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    Some(DurationPlayer::EffectController),
                ),
            ] {
                let mut body = body.clone();
                let [
                    _,
                    Effect {
                        operation: Operation::CreateDelayedTrigger { event, .. },
                        ..
                    },
                ] = body.instructions.as_mut_slice()
                else {
                    panic!("immediate and scheduled effects");
                };
                **event = ir::EventSpec::Turn {
                    players,
                    point: point.clone(),
                };
                let (ast, _, _) = lower(cost, limits, announcement, &body).unwrap();
                let crate::AbilityAst::ActivatedEffects { effects, .. } = ast else {
                    panic!("lowered activation");
                };
                assert_eq!(
                    effects.last(),
                    Some(&EffectSpec::ScheduleEffect {
                        boundary: ScheduleBoundaryKind { step, player },
                        unless_paid: None,
                        effect: crate::ScheduledPayload::CapturedObject {
                            subject: crate::EffectRecipient::Source,
                            action: crate::ScheduledObjectAction::Destroy { condition: None },
                        },
                    })
                );
            }
        }
    }
}
