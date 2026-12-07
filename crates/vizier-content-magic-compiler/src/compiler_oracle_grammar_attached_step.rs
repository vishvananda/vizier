//! Step triggers that bind both the watched permanent and its controller.

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;

use crate::{
    ResolutionPaymentOutcome::{Declined, Paid},
    compiler_triggers::{attached_end_step_damage, attached_object, attached_upkeep},
};

use super::super::{Lowered, Source, aura, mechanics, payment, single_operation, unannounced};

pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    host: Option<aura::Host>,
    source: Source<'_>,
) -> Option<Lowered> {
    if !unannounced(announcement) {
        return None;
    }
    let host = host?;
    if matches!(
        event,
        ir::EventSpec::Turn {
            point: ir::TurnPoint::UpkeepBegins,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        }
    ) {
        return own_upkeep_resolution(body, host, source.clause);
    }
    let ir::EventSpec::Turn {
        point,
        players: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(watched)),
    } = event
    else {
        return None;
    };
    if !matches!(watched.as_ref(), ir::ObjectRef::AttachedTo(aura)
            if matches!(aura.as_ref(), ir::ObjectRef::Source))
    {
        return None;
    }
    match point {
        ir::TurnPoint::UpkeepBegins => upkeep(body, host, source),
        ir::TurnPoint::EndStepBegins if host.creature() => end_step(body),
        _ => None,
    }
}

fn own_upkeep_resolution(
    body: &ir::Program,
    host: aura::Host,
    clause: Option<&str>,
) -> Option<Lowered> {
    use super::super::{attached_effects::resolution_host, tokens};
    use crate::compiler_triggers::{
        attached_upkeep_return_objects, attached_upkeep_sacrifice_token,
    };
    use ir::{Instruction::Effect, ObjectSet, Operation, PlayerRef, PlayerSet::One};

    if host.artifact() {
        return copy_artifact_and_check_names(body);
    }
    if !host.creature() {
        return None;
    }
    if returning_host_and_auras(single_operation(body)) {
        return Some(attached_upkeep_return_objects::return_host_and_auras());
    }
    if let [
        Effect {
            operation:
                Operation::Sacrifice {
                    objects: ObjectSet::One(sacrificed),
                    players: One(PlayerRef::ControllerOf(controller)),
                    choose: None,
                },
            ..
        },
        Effect { operation, .. },
    ] = body.instructions.as_slice()
        && resolution_host(sacrificed)
        && resolution_host(controller)
    {
        let (token, tokens::Recipe::Creature, _) = tokens::creation(operation, clause)? else {
            return None;
        };
        return Some(attached_upkeep_sacrifice_token::sacrifice_and_create_token(
            token,
        ));
    }
    counter_power_destroy(body)
}

fn copy_artifact_and_check_names(body: &ir::Program) -> Option<Lowered> {
    use ir::{
        Comparison, Condition, DistinctProperty, EventZone, Expr, Instruction, KeywordAction,
        NumberTest, ObjectFilter as Filter, ObjectKind, ObjectRef, ObjectSet, Operation,
        PlayerRef::AbilityController, PlayerSet::One, TokenRecipe, TokenSpec, TokenWords,
        ZoneScope,
    };
    let [
        Instruction::Effect {
            operation:
                Operation::CreateTokens {
                    players: One(AbilityController),
                    tokens,
                    entry,
                },
            ..
        },
        Instruction::If {
            condition:
                Condition::Compare {
                    left:
                        Expr::LargestSharedGroup {
                            objects,
                            property: DistinctProperty::Names,
                        },
                    test:
                        NumberTest::Compare {
                            comparison: Comparison::GreaterOrEqual,
                            value: Expr::Constant(minimum),
                        },
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        TokenSpec {
            amount: Expr::Constant(1),
            words: TokenWords::CreatingEffect,
            recipe:
                TokenRecipe::Copy {
                    object: ObjectRef::AttachedToCurrentOrLastKnown(source),
                    exceptions,
                },
        },
    ] = tokens.as_slice()
    else {
        return None;
    };
    let ObjectSet::Zone {
        scope: ZoneScope::Shared(EventZone::Battlefield),
        kind: ObjectKind::Permanent,
        filter: Filter::AllOf(filters),
    } = objects.as_ref()
    else {
        return None;
    };
    let ([
        Filter::CardType(CardType::Artifact),
        Filter::ControlledBy(controller),
    ]
    | [
        Filter::ControlledBy(controller),
        Filter::CardType(CardType::Artifact),
    ]) = filters.as_slice()
    else {
        return None;
    };
    if !matches!(source.as_ref(), ObjectRef::Source)
        || !exceptions.is_empty()
        || entry.controller.is_some()
        || entry.tapped
        || !entry.counters.is_empty()
        || !entry.states.is_empty()
        || !matches!(controller, One(AbilityController))
        || !otherwise.instructions.is_empty()
        || !matches!(
            single_operation(then),
            Some(Operation::Keyword {
                actor: One(AbilityController),
                action: KeywordAction::WinGame
            })
        )
    {
        return None;
    }
    let minimum = u32::try_from(*minimum).ok()?;
    (1..=u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
        .contains(&minimum)
        .then(|| crate::compiler_triggers::attached_upkeep_copy_win::trigger(minimum))
}

fn returning_host_and_auras(operation: Option<&ir::Operation>) -> bool {
    use super::super::attached_effects::resolution_host;
    use ir::{
        EventZone, MovementDestination, ObjectFilter as Filter, ObjectKind, ObjectSet, ZoneScope,
    };
    use oracle_ir_grammar::model::mtg_types::SubType;
    let Some(ir::Operation::Move {
        objects:
            ObjectSet::Zone {
                filter: Filter::AnyOf(filters),
                kind: ObjectKind::Permanent,
                scope: ZoneScope::Shared(EventZone::Battlefield),
            },
        destination: MovementDestination::OwnersHand(arrival),
        qualifiers,
    }) = operation
    else {
        return false;
    };
    let ([Filter::SameObject(host), Filter::AllOf(auras)]
    | [Filter::AllOf(auras), Filter::SameObject(host)]) = filters.as_slice()
    else {
        return false;
    };
    qualifiers.is_empty()
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && resolution_host(host)
        && matches!(
            auras.as_slice(),
            [Filter::Subtype(SubType::Aura), Filter::AttachedTo(attachment)]
                | [Filter::AttachedTo(attachment), Filter::Subtype(SubType::Aura)]
                if matches!(attachment.as_ref(), Filter::SameObject(host) if resolution_host(host))
        )
}

fn counter_power_destroy(body: &ir::Program) -> Option<Lowered> {
    use super::super::{attached_effects::resolution_host, permanents};
    use ir::{
        Comparison, Condition, CounterPlacement, Expr, Information,
        Instruction::{Effect, If},
        ObjectFilter, ObjectSet, Operation, PlayerRef,
        PlayerSet::One,
        Property, Recipients,
    };
    let [
        Effect {
            operation: Operation::PutCounters { placements },
            ..
        },
        If {
            condition:
                Condition::ObjectMatches {
                    object: counted,
                    filter:
                        ObjectFilter::Counters {
                            kind: Some(kind),
                            comparison: Comparison::GreaterOrEqual,
                            value: Expr::Constant(threshold),
                        },
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        CounterPlacement {
            recipients: Recipients::Objects(ObjectSet::One(placed)),
            kind: placed_kind,
            amount: Expr::Constant(1),
            selection: None,
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    let counter_kind = permanents::counter(kind)?;
    if counter_kind != crate::CounterKind::PlusOnePlusZero
        || permanents::counter(placed_kind)? != counter_kind
        || !resolution_host(counted)
        || !resolution_host(placed)
        || !otherwise.instructions.is_empty()
    {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::DealDamage {
                    source,
                    recipients: Recipients::Players(One(PlayerRef::ControllerOf(controller))),
                    amount:
                        Expr::ObjectProperty {
                            object: powered,
                            property: Property::Power,
                            information: Information::CurrentOrLastKnown,
                        },
                    preventable: true,
                    rider: None,
                    additional: additional_damage,
                },
            ..
        },
        Effect {
            operation:
                Operation::Destroy {
                    objects: ObjectSet::One(destroyed),
                    regeneration: false,
                },
            ..
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    if ![source, controller.as_ref(), powered, destroyed]
        .into_iter()
        .all(resolution_host)
    {
        return None;
    }
    let threshold = u32::try_from(*threshold)
        .ok()
        .filter(|amount| *amount > 0)?;
    Some(
        crate::compiler_triggers::attached_upkeep_counter_power_destroy::counter_power_destroy(
            counter_kind,
            threshold,
        ),
    )
}

fn upkeep(body: &ir::Program, host: aura::Host, source: Source<'_>) -> Option<Lowered> {
    if host.creature()
        && let Some(lowered) = reveal_top_land_destroy_else_pump(body)
    {
        return Some(lowered);
    }
    if matches!(
        host,
        aura::Host::Artifact | aura::Host::Creature | aura::Host::Enchantment | aura::Host::Land
    ) && let Some(amount) = variable_prevention_damage(body)
    {
        return Some(attached_upkeep::pay_any_amount_to_prevent_damage(amount));
    }
    let (ir::PlayerRef::EventSubject, cost, outcome, branch) =
        payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    match (outcome, branch.instructions.as_slice()) {
        (Paid, [ir::Instruction::Effect { operation, .. }])
            if host.creature() && tap_observed(operation, false) =>
        {
            let uses_that = source
                .clause
                .is_some_and(|clause| clause.ends_with("untap that creature."));
            Some(attached_upkeep::pay_to_untap(
                mechanics::fixed_mana(cost)?,
                uses_that,
            ))
        }
        (
            Declined,
            [
                ir::Instruction::Effect {
                    operation: damage, ..
                },
                ir::Instruction::Effect { operation: tap, .. },
            ],
        ) if host.creature() && tap_observed(tap, true) => {
            Some(attached_upkeep::pay_or_damage_and_tap(
                mechanics::fixed_mana(cost)?,
                damage_to_observed_player(damage)?,
            ))
        }
        (Declined, [ir::Instruction::Effect { operation, .. }]) => {
            if host.artifact()
                && matches!(
                    cost.parts.as_slice(),
                    [ir::CostPart::Sacrifice {
                        objects: ir::ObjectSet::One(ir::ObjectRef::EventSubject),
                        choose: None,
                    }]
                )
            {
                return Some(attached_upkeep::sacrifice_artifact_or_damage(
                    damage_to_observed_player(operation)?,
                ));
            }
            if host.land()
                && matches!(
                    operation,
                    ir::Operation::Destroy {
                        objects: ir::ObjectSet::One(ir::ObjectRef::EventSubject),
                        regeneration: true,
                    }
                )
            {
                let (mana, life) = mana_or_life(cost)?;
                return Some(attached_upkeep::destroy_land_unless_paid(mana, life));
            }
            None
        }
        _ => None,
    }
}

fn reveal_top_land_destroy_else_pump(body: &ir::Program) -> Option<Lowered> {
    use ir::{
        Expr,
        Instruction::{Effect, If},
        ObjectFilter as Filter, ObjectSet, Operation,
        PlayerSet::One,
    };

    let [
        Effect {
            operation:
                Operation::Reveal {
                    objects:
                        ObjectSet::Take {
                            objects: library,
                            count: Expr::Constant(1),
                            from: ir::SequenceEnd::Top,
                        },
                },
            result,
        },
        If {
            condition: land,
            then: destroy,
            otherwise: pump,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };

    let ir::Condition::Compare {
        left: Expr::CountObjects(matching),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = land
    else {
        return None;
    };

    if !matches!(
        library.as_ref(),
        ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                players: One(ir::PlayerRef::EventSubject),
                zone: ir::EventZone::Library
            },
            kind: ir::ObjectKind::Card,
            filter: Filter::Any,
        }
    ) || !matches!(matching.as_ref(), ObjectSet::Matching {
        objects, filter: Filter::CardType(CardType::Land),
    } if matches!(objects.as_ref(), ObjectSet::Observed(id) if id.0 == result.0))
        || !matches!(
            single_operation(destroy)?,
            Operation::Destroy {
                objects: ObjectSet::One(ir::ObjectRef::EventSubject),
                regeneration: true,
            }
        )
    {
        return None;
    }

    let Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = single_operation(pump)?
    else {
        return None;
    };
    let [
        ir::Change::Pump {
            power: Expr::Constant(power),
            toughness: Expr::Constant(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    if !matches!(objects, ObjectSet::One(ir::ObjectRef::EventSubject)) {
        return None;
    }
    Some(
        crate::compiler_triggers::attached_triggers::reveal_top_land_destroy_else_pump(
            *power, *toughness,
        ),
    )
}

fn variable_prevention_damage(body: &ir::Program) -> Option<i64> {
    use ir::{
        DamageRider, Expr, Instruction::Effect, Operation, PlayerRef::EventSubject, PlayerSet::One,
    };
    let [
        Effect {
            operation:
                Operation::PayAnyAmount {
                    actor: One(EventSubject),
                    resource: ir::PaidResource::Mana,
                },
            result: payment,
        },
        Effect {
            operation:
                Operation::DealDamage {
                    source: ir::ObjectRef::Source,
                    recipients: ir::Recipients::Players(One(EventSubject)),
                    amount: Expr::Constant(amount),
                    rider: Some(DamageRider::Prevented(Expr::Performed(prevented))),
                    preventable: true,
                    additional: additional_damage,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (additional_damage.is_empty() && *amount > 0 && payment.0 == prevented.0).then_some(*amount)
}

fn tap_observed(operation: &ir::Operation, desired: bool) -> bool {
    matches!(operation, ir::Operation::SetTapped {
        objects: ir::ObjectSet::One(ir::ObjectRef::EventSubject),
        tapped,
    } if *tapped == desired)
}

fn damage_to_observed_player(operation: &ir::Operation) -> Option<i64> {
    let ir::Operation::DealDamage {
        source: ir::ObjectRef::Source,
        recipients: ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::EventSubject)),
        amount: ir::Expr::Constant(amount),
        preventable: true,
        rider: None,
        additional: additional_damage,
    } = operation
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    (*amount > 0).then_some(*amount)
}

fn mana_or_life(cost: &ir::Cost) -> Option<(u32, u16)> {
    let [ir::CostPart::Choice(alternatives)] = cost.parts.as_slice() else {
        return None;
    };
    let [first, second] = alternatives.as_slice() else {
        return None;
    };
    generic_mana_and_life(first, second).or_else(|| generic_mana_and_life(second, first))
}

fn generic_mana_and_life(mana: &ir::Cost, life: &ir::Cost) -> Option<(u32, u16)> {
    let [ir::CostPart::Mana(symbols)] = mana.parts.as_slice() else {
        return None;
    };
    let [ir::ManaSymbol::Generic(mana)] = symbols.as_slice() else {
        return None;
    };
    let [ir::CostPart::Life(ir::Expr::Constant(life))] = life.parts.as_slice() else {
        return None;
    };
    (*mana > 0 && *life > 0).then_some((*mana, u16::try_from(*life).ok()?))
}

fn end_step(body: &ir::Program) -> Option<Lowered> {
    let [
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() {
        return None;
    }
    let (filter, negated_condition) = match condition {
        ir::Condition::Not(condition) => (observed_subject_filter(condition)?, true),
        condition => (observed_subject_filter(condition)?, false),
    };
    let history = match (filter, negated_condition) {
        (ir::ObjectFilter::Condition(history), true) => history,
        (ir::ObjectFilter::Condition(history), false) => {
            let ir::Condition::Not(history) = history.as_ref() else {
                return None;
            };
            history
        }
        (ir::ObjectFilter::Not(filter), false) => {
            let ir::ObjectFilter::Condition(history) = filter.as_ref() else {
                return None;
            };
            history
        }
        _ => return None,
    };
    let ir::Condition::Compare {
        left:
            ir::Expr::EventHistory {
                event,
                window: ir::HistoryWindow::ThisTurn,
                measure: ir::HistoryMeasure::Occurrences,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = history.as_ref()
    else {
        return None;
    };
    if !matches!(
        event.as_ref(),
        ir::EventSpec::Object {
            event: ir::ObjectEvent::Attacks,
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Candidate),
        }
    ) {
        return None;
    }
    let operation = single_operation(then)?;
    if matches!(
        operation,
        ir::Operation::Destroy {
            objects: ir::ObjectSet::One(ir::ObjectRef::EventSubject),
            regeneration: true,
        }
    ) {
        Some(attached_object::destroy_unless_attacked())
    } else {
        Some(attached_end_step_damage::damage_unless_attacked(
            damage_to_observed_player(operation)?,
        ))
    }
}

fn observed_subject_filter(condition: &ir::Condition) -> Option<&ir::ObjectFilter> {
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::EventSubject,
        filter,
    } = condition
    else {
        return None;
    };
    Some(filter)
}
