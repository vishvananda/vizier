//! Counter changes performed by a resolving source-referential ability.

use std::collections::BTreeMap;

use super::query::RulesQuery;

use super::EngineFault;
use crate::state::{GameInt, MagicEventKind, ObjectReference, TargetRef};

#[doc(hidden)]
pub use super::counter_kind::kind_id;

pub(crate) fn kind_id_from_runtime_tag(counter: i64) -> Option<crate::state::CounterKindId> {
    vizier_content_magic::CounterKind::from_runtime_tag(counter).map(kind_id)
}

pub(super) fn target_count<'a>(
    engine: impl Into<super::query::RulesQuery<'a>>,
    target: &TargetRef,
    counter_kind: i64,
) -> Option<i64> {
    let kind = kind_id_from_runtime_tag(counter_kind)?;
    let engine = engine.into();
    match target {
        TargetRef::Object(object) => {
            let object = engine.object(*object)?;
            Some(
                Some(object)
                    .filter(|state| {
                        !matches!(&state.role, crate::state::ObjectRole::Permanent(permanent) if permanent.phased_out)
                    })
                    .and_then(|state| state.counters.get(&kind))
                    .copied()
                    .unwrap_or(GameInt::ZERO)
                    .get(),
            )
        }
        TargetRef::Player(player) => Some(
            engine
                .player(*player)?
                .counters
                .get(&kind)
                .copied()
                .unwrap_or(GameInt::ZERO)
                .get(),
        ),
        TargetRef::Team(_) => None,
    }
}

pub(super) fn pay_amount(
    engine: &super::MagicEngine,
    source: vizier_core::ObjectId,
    counter: vizier_content_magic::CounterKind,
    amount: i64,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let before = target_count(engine, &TargetRef::Object(source), counter.runtime_tag())
        .ok_or(EngineFault::AbilityDefinition)?;
    if amount < 0 || amount > before {
        return Err(EngineFault::AbilityDefinition);
    }
    if amount > 0 {
        change(
            engine,
            &ObjectReference::Live(source),
            counter.runtime_tag(),
            -amount,
            mutations,
        )?;
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn ability_target_count(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    target: &TargetRef,
    counter_kind: i64,
) -> Option<i64> {
    query.reference_object(source)?;
    if let Some(count) = target_count(query, target, counter_kind) {
        return Some(count);
    }
    kind_id_from_runtime_tag(counter_kind)?;
    let (ObjectReference::LastKnown(known), TargetRef::Object(target)) = (source, target) else {
        return None;
    };
    // A source-bound counter mutation has no current counters after that
    // incarnation leaves. Do not substitute its successor or a foreign source.
    let source = query.last_known(*known)?;
    (source.object.id == *target && query.object(*target).is_none()).then_some(0)
}

pub(super) fn ability_query_count(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    target: &TargetRef,
    counter_kind: i64,
) -> Option<i64> {
    if let Some(count) = target_count(query, target, counter_kind) {
        return Some(count);
    }
    let kind = kind_id_from_runtime_tag(counter_kind)?;
    let (ObjectReference::LastKnown(known), TargetRef::Object(target)) = (source, target) else {
        return None;
    };
    let snapshot = query.last_known(*known)?;
    (snapshot.object.id == *target && query.object(*target).is_none()).then(|| {
        snapshot
            .object
            .counters
            .get(&kind)
            .copied()
            .unwrap_or(GameInt::ZERO)
            .get()
    })
}

pub(super) fn change_target<'a>(
    engine: impl Into<RulesQuery<'a>>,
    target: &TargetRef,
    counter_kind: i64,
    amount: i64,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let engine = engine.into();
    match target {
        TargetRef::Object(object) => change(
            engine,
            &ObjectReference::Live(*object),
            counter_kind,
            amount,
            mutations,
        ),
        TargetRef::Player(player) => {
            change_player(engine, *player, counter_kind, amount, mutations)
        }
        TargetRef::Team(_) => Err(EngineFault::ProgramEvaluation),
    }
}

/// Plans a single counter change or a group resolved at the same instruction.
pub(super) fn plan_effect(
    query: RulesQuery<'_>,
    effect: &super::evaluator::ProgramEffect,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<bool, EngineFault> {
    use super::evaluator::ProgramEffect;
    use crate::state::EvaluatedProposal;

    match effect {
        ProgramEffect::CounterChange {
            target,
            counter_kind,
            amount,
        }
        | ProgramEffect::Proposal(EvaluatedProposal::CounterChange {
            target,
            counter_kind,
            amount,
        }) => change_target(query, target, *counter_kind, *amount, mutations)?,
        ProgramEffect::Proposal(EvaluatedProposal::CounterChangeBatch { changes }) => {
            let changes = changes.iter().map(|(target, counter_kind, amount)| {
                Ok((
                    target,
                    kind_id_from_runtime_tag(*counter_kind)
                        .ok_or(EngineFault::ProgramEvaluation)?,
                    *amount,
                ))
            });
            plan_target_batch(query, changes, mutations)?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Keep the most recent planned quantity per recipient and kind. A simultaneous
/// group must not rescan its growing event list for each distinct counter.
pub(super) fn plan_target_batch<'a>(
    query: RulesQuery<'_>,
    changes: impl IntoIterator<
        Item = Result<(&'a TargetRef, crate::state::CounterKindId, i64), EngineFault>,
    >,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let game = query.address().game;
    let mut quantities = mutations
        .iter()
        .filter_map(|event| match event {
            MagicEventKind::ObjectCounterChanged {
                object,
                kind,
                after,
                ..
            } => Some(((TargetRef::Object(*object), *kind), *after)),
            MagicEventKind::PlayerCounterChanged {
                game: changed_game,
                player,
                kind,
                after,
                ..
            } if *changed_game == game => Some(((TargetRef::Player(*player), *kind), *after)),
            _ => None,
        })
        .collect::<BTreeMap<_, _>>();
    let mut batch = Vec::new();
    for change in changes {
        let (target, kind, amount) = change?;
        let counters = match target {
            TargetRef::Object(id) => {
                let Some(object) = query.object(*id) else {
                    continue;
                };
                if matches!(&object.role, crate::state::ObjectRole::Permanent(permanent) if permanent.phased_out)
                {
                    continue;
                }
                &object.counters
            }
            TargetRef::Player(id) => {
                &query
                    .player(*id)
                    .ok_or(EngineFault::ProgramEvaluation)?
                    .counters
            }
            TargetRef::Team(_) => return Err(EngineFault::ProgramEvaluation),
        };
        let key = (target.clone(), kind);
        let current = quantities
            .get(&key)
            .or_else(|| counters.get(&kind))
            .copied()
            .unwrap_or(GameInt::ZERO);
        let Some((before, after)) =
            vizier_engine::counter::plan_change_after(current, amount.into(), std::iter::empty())
                .map_err(|_| EngineFault::ProgramEvaluation)?
        else {
            continue;
        };
        quantities.insert(key, after);
        batch.push(match target {
            TargetRef::Object(object) => MagicEventKind::ObjectCounterChanged {
                object: *object,
                kind,
                before,
                after,
                by: None,
            },
            TargetRef::Player(player) => MagicEventKind::PlayerCounterChanged {
                game,
                player: *player,
                kind,
                before,
                after,
            },
            TargetRef::Team(_) => return Err(EngineFault::ProgramEvaluation),
        });
    }
    mutations.extend(batch);
    Ok(())
}

pub(super) fn change_player(
    engine: RulesQuery<'_>,
    player: vizier_core::PlayerId,
    counter_kind: i64,
    amount: i64,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let kind = kind_id_from_runtime_tag(counter_kind).ok_or(EngineFault::ProgramEvaluation)?;
    let state = engine
        .player(player)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let before = state.counters.get(&kind).copied().unwrap_or(GameInt::ZERO);
    let prior = mutations.iter().filter_map(|event| match event {
        MagicEventKind::PlayerCounterChanged {
            game,
            player: changed_player,
            kind: changed_kind,
            after,
            ..
        } if *game == engine.address().game
            && *changed_player == player
            && *changed_kind == kind =>
        {
            Some(*after)
        }
        _ => None,
    });
    if let Some((before, after)) =
        vizier_engine::counter::plan_change_after(before, amount.into(), prior)
            .map_err(|_| EngineFault::ProgramEvaluation)?
    {
        mutations.push(MagicEventKind::PlayerCounterChanged {
            game: engine.address().game,
            player,
            kind,
            before,
            after,
        });
    }
    Ok(())
}

pub(super) fn change<'a>(
    engine: impl Into<RulesQuery<'a>>,
    source: &ObjectReference,
    counter_kind: i64,
    amount: i64,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let kind = kind_id_from_runtime_tag(counter_kind).ok_or(EngineFault::ProgramEvaluation)?;
    change_kind(engine.into(), source, kind, amount, mutations)
}

/// Propose a change for any counter kind, including kinds without Oracle vocabulary.
pub(super) fn change_kind(
    engine: RulesQuery<'_>,
    source: &ObjectReference,
    kind: crate::state::CounterKindId,
    amount: i64,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let ObjectReference::Live(object) = source else {
        return Ok(());
    };
    let Some(state) = engine.object(*object) else {
        return Ok(());
    };
    if matches!(&state.role, crate::state::ObjectRole::Permanent(permanent) if permanent.phased_out)
    {
        return Ok(());
    }
    let before = state.counters.get(&kind).copied().unwrap_or(GameInt::ZERO);
    let prior = mutations.iter().filter_map(|event| match event {
        MagicEventKind::ObjectCounterChanged {
            object: changed_object,
            kind: changed_kind,
            after,
            ..
        } if changed_object == object && *changed_kind == kind => Some(*after),
        _ => None,
    });
    mutations.extend(object_counter_change(
        *object,
        kind,
        before,
        amount.into(),
        prior,
    )?);
    Ok(())
}

pub(super) fn object_counter_change(
    object: vizier_core::ObjectId,
    kind: crate::state::CounterKindId,
    before: GameInt,
    amount: GameInt,
    prior: impl DoubleEndedIterator<Item = GameInt>,
) -> Result<Option<MagicEventKind>, EngineFault> {
    Ok(
        vizier_engine::counter::plan_change_after(before, amount, prior)
            .map_err(|_| EngineFault::ProgramEvaluation)?
            .map(|(before, after)| MagicEventKind::ObjectCounterChanged {
                object,
                kind,
                before,
                after,
                by: None,
            }),
    )
}

pub(super) fn pay_cost<'a>(
    engine: impl Into<RulesQuery<'a>>,
    source: vizier_core::ObjectId,
    cost: vizier_content_magic::SourceCounterCostDefinition,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let engine = engine.into();
    let state = engine
        .object(source)
        .ok_or(EngineFault::AbilityDefinition)?;
    let kind = kind_id(cost.counter);
    let before = state.counters.get(&kind).copied().unwrap_or(GameInt::ZERO);
    let amount = i64::from(cost.count);
    if before.get() < amount {
        return Err(EngineFault::AbilityDefinition);
    }
    let after = before
        .checked_add((-amount).into())
        .map_err(|_| EngineFault::AbilityDefinition)?;
    mutations.push(MagicEventKind::ObjectCounterChanged {
        object: source,
        kind,
        before,
        after,
        by: None,
    });
    Ok(())
}

/// Reports whether the exact source incarnation carries the counters removed
/// by an activation cost.
pub(super) fn cost_is_payable<'a>(
    engine: impl Into<RulesQuery<'a>>,
    source: vizier_core::ObjectId,
    cost: vizier_content_magic::SourceCounterCostDefinition,
) -> bool {
    engine.into().object(source).is_some_and(|state| {
        state
            .counters
            .get(&kind_id(cost.counter))
            .copied()
            .unwrap_or(GameInt::ZERO)
            .get()
            >= i64::from(cost.count)
    })
}

#[cfg(test)]
#[path = "source_counter_keyword_tests.rs"]
pub(in crate::game) mod keyword_tests;

#[cfg(test)]
#[path = "source_counter_sequence_tests.rs"]
pub(in crate::game) mod sequence_tests;
