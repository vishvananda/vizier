//! Hash the production additional-cost plan, not an inferred net life delta.
use super::super::PaymentPosition;
use super::Bindings;
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::state::{MagicEventKind, RegionScope, ZoneDestination};
use crate::{ManaAbilityActivation, SimulationPaymentSelection};
use vizier_core::CanonicalHasher;

pub(super) fn encode(
    bindings: &Bindings<'_>,
    hash: &mut CanonicalHasher,
    cursor: &InFlightAction,
    selection: &SimulationPaymentSelection,
    settled: &PaymentPosition,
) -> Option<()> {
    let engine = bindings.root.engine();
    let context = bindings.root.context().ok()?;
    let sources = selection
        .sources
        .iter()
        .map(|source| {
            Some(ManaAbilityActivation {
                source: context.object(source.source).ok()?,
                ability_ordinal: source.ordinal,
                mana_kind: source.mana,
                sacrifice: source
                    .sacrifice
                    .map(|object| context.object(object))
                    .transpose()
                    .ok()?,
                counters_removed: source.counters_removed,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let special = selection
        .special_sources
        .iter()
        .map(|source| context.effect(*source).ok())
        .collect::<Option<Vec<_>>>()?;
    let mut cursor = cursor.clone();
    // The comparison root has not staged this complete selection. Use the
    // same cursor owner as a real Pay rather than hashing its empty prefix.
    for handle in &selection.sacrifices {
        cursor
            .record_sacrifice(context.object(*handle).ok()?)
            .ok()?;
    }
    for offer in &selection.counters {
        cursor
            .record_counter_pick(crate::state::CounterPick {
                object: context.object(offer.object).ok()?,
                kind: offer.kind,
            })
            .ok()?;
    }
    let ordered = if let InFlightStage::Payment(choices) = &cursor.stage {
        engine.slot_ordered_cost_objects(cursor.decision_player, cursor.subject, choices)
    } else {
        None
    };
    if let Some(ordered) = ordered {
        cursor.order_sacrifices(ordered).ok()?;
    }
    cursor.spent_floating.clone_from(&selection.floating);
    let rewards = crate::game::analysis::simulation_triggered_mana::bind_payment(
        &selection.triggered_mana,
        |handle| context.object(handle),
    )
    .ok()?;
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return None;
    };
    let payer = bindings.root.payer();
    let (mut available, held) = if selection.floating_assignments.is_empty() {
        (
            engine.chosen_floating(Some(&cursor), payer)?.chosen,
            Vec::new(),
        )
    } else {
        let held = crate::game::mana_floating::reserve(
            &engine.player(payer)?.mana,
            &cursor.spent_floating,
            &selection.floating,
            &selection.floating_assignments,
        )?;
        (held.available, held.held)
    };
    let source_plan = engine
        .source_activation_plan_for_subject(
            bindings.root.payer(),
            cursor.subject,
            &sources,
            &special,
            Some(&rewards),
            &mut available,
        )
        .ok()?;
    available.extend(held.into_iter().map(|(_, unit)| unit));
    // Include actual production units before the subject spends them. A
    // fully spent unit's restrictions/riders still affect payment semantics.
    // Newly captured LKI sources are resolved only against the exact settled
    // fork, then normalized to their already permitted old root identity.
    hash.u64(available.len() as u64);
    for unit in &available {
        bindings.unit(hash, unit, settled.engine())?;
    }
    let plan = engine.additional_cost_plan(
        bindings.root.payer(),
        cursor.subject,
        choices,
        source_plan.preceding_zone_changes_and_captures(),
        &source_plan.mutations,
    )?;
    // A random discard cannot be promised from an announcement quote. The
    // actual identities selected by the later authoritative roll are unknown.
    if !plan.random_discards.is_empty() {
        return None;
    }
    hash.u64(plan.mutations.len() as u64);
    for mutation in &plan.mutations {
        match mutation {
            MagicEventKind::LifeChanged {
                player,
                before,
                after,
                ..
            } => {
                hash.tag(1);
                hash.u32(player.0);
                hash.i64(before.checked_sub(*after).ok()?.get());
            }
            MagicEventKind::PermanentChanged {
                object,
                before,
                after,
                ..
            } => {
                hash.tag(2);
                bindings.object(hash, *object)?;
                hash.tag(u8::from(before.tapped));
                hash.tag(u8::from(after.tapped));
            }
            _ => return None,
        }
    }
    hash.u64(plan.zone_change_batches.len() as u64);
    for batch in &plan.zone_change_batches {
        hash.u64(batch.len() as u64);
        for request in batch {
            bindings.object(hash, request.object)?;
            hash.tag(super::cost_reason::tag(request.reason)?);
            match &request.destination {
                ZoneDestination::Move {
                    game,
                    location,
                    counters,
                    copy,
                    ..
                } => {
                    if *game != engine.state.active_game_id()
                        || location.container.is_some()
                        || !counters.is_empty()
                        || copy.is_some()
                    {
                        return None;
                    }
                    let region = engine.active_game().regions.get(location.region)?;
                    hash.tag(1);
                    hash.tag(region.kind as u8);
                    match region.scope {
                        RegionScope::Shared => hash.tag(1),
                        RegionScope::Player(region_owner) => {
                            hash.tag(2);
                            hash.u32(region_owner.0);
                        }
                        _ => return None,
                    }
                }
                ZoneDestination::Retire => hash.tag(2),
            }
        }
    }
    Some(())
}
