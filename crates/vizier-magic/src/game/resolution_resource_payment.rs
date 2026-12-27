//! Optional resource payments made after an ability has begun resolving.

use vizier_content_magic::{ResolutionPaymentCost, ResolutionPaymentOutcome};
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::query::RulesQuery;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{MagicEventKind, ObjectReference, ObjectRole, StackChoices, ZoneKind};

struct PreparedPayment {
    player: PlayerId,
    amount: i64,
    counter: Option<vizier_content_magic::CounterKind>,
    player_counter: Option<vizier_content_magic::CounterKind>,
    places_counter: bool,
    mills_cards: bool,
    affordable: bool,
    event: Option<MagicEventKind>,
}

pub(super) fn choice<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<(PlayerId, i64, Vec<ObjectId>)> {
    let engine = engine.into();
    let payment = prepare(engine, stack_object, &StackChoices::default())?;
    Some((
        payment.player,
        payment.amount,
        payment
            .affordable
            .then_some(stack_object)
            .into_iter()
            .collect(),
    ))
}

fn prepare<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
    choices: &StackChoices,
) -> Option<PreparedPayment> {
    let engine = engine.into();
    let ability = engine.resolution_ability(stack_object)?;
    engine.reference_object(&ability.source)?;
    let payment = engine
        .pack
        .catalog()
        .ability(ability.definition)?
        .resolution_payment
        .as_ref()?;
    let player = super::triggers::resolution_trigger_player(engine, &ability, payment.payer)?;
    engine.player(player)?;
    match &payment.cost {
        ResolutionPaymentCost::FixedPlayerCounters { counter, amount } => {
            let events = super::player_counter_cost::plan(
                engine,
                player,
                *counter,
                &[u64::from(*amount)],
                &[],
            );
            let event = events.and_then(|events| {
                let [event] = <[_; 1]>::try_from(events).ok()?;
                Some(event)
            });
            let affordable = event.is_some();
            Some(PreparedPayment {
                player,
                amount: i64::from(*amount),
                counter: None,
                player_counter: Some(*counter),
                places_counter: false,
                mills_cards: false,
                affordable,
                event,
            })
        }
        ResolutionPaymentCost::Life { amount } => {
            let affordable =
                super::life_paid_mana::can_pay_life(engine, player, u64::from(*amount));
            let before = engine.player(player)?.life;
            Some(PreparedPayment {
                player,
                amount: i64::from(*amount),
                counter: None,
                player_counter: None,
                places_counter: false,
                mills_cards: false,
                affordable,
                event: affordable.then(|| MagicEventKind::LifeChanged {
                    game: engine.address().game,
                    player,
                    before,
                    after: before
                        .checked_sub(CheckedI64::new(i64::from(*amount)))
                        .expect("affordable bounded life payment"),
                }),
            })
        }
        ResolutionPaymentCost::MillCards { count } => {
            let library = engine.optional_location(ZoneKind::Library, Some(player))?;
            Some(PreparedPayment {
                player,
                amount: i64::from(*count),
                counter: None,
                player_counter: None,
                places_counter: false,
                mills_cards: true,
                affordable: engine.objects_in(library).len() >= usize::from(*count),
                event: None,
            })
        }
        // The power is read as the ability resolves, or as the source last
        // had it (rule 608.2h).
        ResolutionPaymentCost::SourcePowerLife => {
            let amount = super::resolution_number::evaluate(
                engine,
                &vizier_content_magic::ResolutionNumberExpression::SourcePower,
                super::resolution_number::NumberInputs {
                    choices,
                    activation_choices: Some(&ability.choices),
                    source: Some(&ability.source),
                    captured: Some(&ability.captured),
                },
            )?
            .max(0);
            let affordable =
                super::life_paid_mana::can_pay_life(engine, player, u64::try_from(amount).ok()?);
            let before = engine.player(player)?.life;
            Some(PreparedPayment {
                player,
                amount,
                counter: None,
                player_counter: None,
                places_counter: false,
                mills_cards: false,
                affordable,
                event: (affordable && amount > 0).then(|| MagicEventKind::LifeChanged {
                    game: engine.address().game,
                    player,
                    before,
                    after: before
                        .checked_sub(CheckedI64::new(amount))
                        .expect("affordable life payment"),
                }),
            })
        }
        ResolutionPaymentCost::PerSourceCounterLife { amount, counter } => {
            let source = match ability.source {
                ObjectReference::Live(source) => engine.object(source).filter(|source| {
                    !matches!(&source.role, ObjectRole::Permanent(permanent) if permanent.phased_out)
                }),
                ObjectReference::LastKnown(_) => None,
            }?;
            let count = source
                .counters
                .get(&super::source_counter::kind_id(*counter))
                .copied()
                .unwrap_or(CheckedI64::ZERO);
            let amount = count.get().checked_mul(i64::from(*amount))?;
            let affordable =
                super::life_paid_mana::can_pay_life(engine, player, u64::try_from(amount).ok()?);
            let before = engine.player(player)?.life;
            Some(PreparedPayment {
                player,
                amount,
                counter: None,
                player_counter: None,
                places_counter: false,
                mills_cards: false,
                affordable,
                event: affordable.then(|| MagicEventKind::LifeChanged {
                    game: engine.address().game,
                    player,
                    before,
                    after: before
                        .checked_sub(CheckedI64::new(amount))
                        .expect("affordable bounded cumulative life payment"),
                }),
            })
        }
        ResolutionPaymentCost::SourceCounters { counter, amount } => {
            let amount = super::resolution_number::evaluate(
                engine,
                amount,
                super::resolution_number::NumberInputs {
                    choices,
                    activation_choices: Some(&ability.choices),
                    source: Some(&ability.source),
                    captured: Some(&ability.captured),
                },
            )?;
            let source = match ability.source {
                ObjectReference::Live(source) => engine.object(source).filter(|object| !matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.phased_out)),
                ObjectReference::LastKnown(_) => None,
            };
            let kind = super::source_counter::kind_id(*counter);
            let before = source
                .and_then(|source| source.counters.get(&kind))
                .copied()
                .unwrap_or(CheckedI64::ZERO);
            let affordable = amount >= 0 && before.get() >= amount;
            let event = if affordable && amount > 0 {
                let ObjectReference::Live(object) = ability.source else {
                    return None;
                };
                Some(MagicEventKind::ObjectCounterChanged {
                    object,
                    kind,
                    before,
                    after: before.checked_sub(CheckedI64::new(amount)).ok()?,
                    by: None,
                })
            } else {
                None
            };
            Some(PreparedPayment {
                player,
                amount,
                counter: Some(*counter),
                player_counter: None,
                places_counter: false,
                mills_cards: false,
                affordable,
                event,
            })
        }
        ResolutionPaymentCost::PerSourceCounterPlacement {
            counter,
            placed_counter,
            amount,
        } => {
            let ObjectReference::Live(object) = ability.source else {
                return None;
            };
            let source = engine.object(object).filter(|source| {
                matches!(&source.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
            })?;
            let count = source
                .counters
                .get(&super::source_counter::kind_id(*counter))
                .copied()
                .unwrap_or(CheckedI64::ZERO);
            let amount = counter_placement_amount(count, *amount)?;
            let kind = super::source_counter::kind_id(*placed_counter);
            let before = source
                .counters
                .get(&kind)
                .copied()
                .unwrap_or(CheckedI64::ZERO);
            let after = before.checked_add(CheckedI64::new(amount)).ok();
            Some(PreparedPayment {
                player,
                amount,
                counter: Some(*placed_counter),
                player_counter: None,
                places_counter: true,
                mills_cards: false,
                affordable: amount >= 0 && after.is_some(),
                event: after.and_then(|after| {
                    (amount > 0).then_some(MagicEventKind::ObjectCounterChanged {
                        object,
                        kind,
                        before,
                        after,
                        by: None,
                    })
                }),
            })
        }
        ResolutionPaymentCost::AnyLife { .. } => {
            let (player, amount, event) =
                super::chosen_life_payment::event(engine, stack_object, choices)?;
            Some(PreparedPayment {
                player,
                amount,
                counter: None,
                player_counter: None,
                places_counter: false,
                mills_cards: false,
                affordable: true,
                event,
            })
        }
        _ => None,
    }
}

pub(super) fn counter_placement_amount(
    age_counters: CheckedI64,
    per_age_counter: u16,
) -> Option<i64> {
    (age_counters.get() >= 0)
        .then_some(())
        .and_then(|()| age_counters.get().checked_mul(i64::from(per_age_counter)))
}

pub(super) fn has_number_payment<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> bool {
    let engine = engine.into();
    if super::player_counter_payment::is_payment(engine, stack_object)
        || super::chosen_life_payment::is_payment(engine, stack_object)
    {
        return true;
    }
    engine
        .resolution_ability(stack_object)
        .is_some_and(|ability| {
            if engine.reference_object(&ability.source).is_none()
                || engine.player(ability.controller).is_none()
            {
                return false;
            }
            engine
                .pack
                .catalog()
                .ability(ability.definition)
                .is_some_and(|definition| {
                    definition.resolution_number_choice.is_some()
                        && definition
                            .resolution_payment
                            .as_ref()
                            .is_some_and(|payment| {
                                matches!(payment.cost, ResolutionPaymentCost::SourceCounters { .. })
                            })
                })
        })
}

pub(super) fn current_candidates<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<Vec<ObjectId>> {
    let engine = engine.into();
    choice(engine, stack_object).map(|(_, _, candidates)| candidates)
}

pub(super) fn prompt<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<String> {
    let engine = engine.into();
    let payment = prepare(engine, stack_object, &StackChoices::default())?;
    Some(if payment.mills_cards {
        if payment.amount == 1 {
            "Mill a card?".to_owned()
        } else {
            format!("Mill {} cards?", payment.amount)
        }
    } else if payment.player_counter.is_some() {
        format!("Pay {} energy?", payment.amount)
    } else if payment.places_counter {
        format!("Put {} counters on this source?", payment.amount)
    } else if payment.counter.is_some() {
        format!("Remove {} counters from this source?", payment.amount)
    } else {
        format!("Pay {} life?", payment.amount)
    })
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    paid: bool,
) -> MagicOutcome {
    finish_with_choices(engine, meta, stack_object, paid, StackChoices::default())
}

pub(super) fn finish_with_choices(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    paid: bool,
    choices: StackChoices,
) -> MagicOutcome {
    if super::player_counter_payment::is_payment(engine.rules_query(), stack_object) {
        return super::player_counter_payment::finish(engine, meta, stack_object, paid, choices);
    }
    let payment_change = if paid {
        let Some(payment) = prepare(engine.rules_query(), stack_object, &choices)
            .filter(|payment| payment.affordable)
        else {
            return super::command::faulted(EngineFault::AbilityDefinition);
        };
        if payment.mills_cards {
            return finish_mill(engine, meta, stack_object, choices, &payment);
        }
        payment.event
    } else {
        None
    };
    engine.resolve_stack_ability_payment_outcome(
        meta,
        stack_object,
        if paid {
            ResolutionPaymentOutcome::Paid
        } else {
            ResolutionPaymentOutcome::Declined
        },
        choices,
        super::payment::ManaSourcePaymentPlan::default(),
        payment_change,
    )
}

fn finish_mill(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    choices: StackChoices,
    payment: &PreparedPayment,
) -> MagicOutcome {
    let query = engine.rules_query();
    let (Some(library), Some(graveyard), Ok(count)) = (
        query.optional_location(ZoneKind::Library, Some(payment.player)),
        query.optional_location(ZoneKind::Graveyard, Some(payment.player)),
        usize::try_from(payment.amount),
    ) else {
        return super::command::faulted(EngineFault::AbilityDefinition);
    };
    let Ok(count) = crate::game::counted_replacement::milled_cards(query, payment.player, count)
    else {
        return super::command::faulted(EngineFault::ProgramEvaluation);
    };
    let requests = query
        .objects_in(library)
        .iter()
        .rev()
        .take(count)
        .map(|card| super::zone_move::mill_request(*card, query.address().game, graveyard))
        .collect::<Vec<_>>();
    // The choice is affordable before applying replacement effects. A
    // replacement of the zone move doesn't turn a chosen payment into a decline.
    engine.resolve_stack_ability_object_payment_outcome(
        meta,
        stack_object,
        ResolutionPaymentOutcome::Paid,
        choices,
        requests,
    )
}
