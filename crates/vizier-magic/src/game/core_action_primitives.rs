//! Core actions whose planning is independent of spell or trigger ownership.

use vizier_core::PlayerId;

use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::evaluator::CoreActionEffect;
use super::query::RulesQuery;
use super::{EngineFault, ObjectReference};
use crate::state::TargetRef;

/// Plans the self-contained core actions handled outside the main dispatcher.
/// Returns whether this module recognized `action`.
pub(super) fn plan(
    game: &super::MagicEngine,
    engine: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    action: &CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<bool, EngineFault> {
    match action {
        CoreActionEffect::RelocateWithAttachmentChoice { .. } => {
            super::aura_reincarnation::plan(game, source, action, sink)?;
        }
        CoreActionEffect::TransferCounters { .. } => {
            super::counter_move::plan(game, action, sink.mutations)?;
        }
        CoreActionEffect::GiveAnotherOfEachCounter { recipient } => {
            super::counter_duplicate::plan_another(engine, game.state.active_game_id(), recipient, sink.mutations)?;
        }
        CoreActionEffect::DuplicateDepartedCounters {
            donor,
            destination,
            maximum,
        } => super::counter_duplicate::plan(engine, donor, destination, *maximum, sink.mutations)?,
        CoreActionEffect::RemoveAllCountersFromObject { .. } => {
            super::counter_remove_all::plan(game, action, sink.mutations)?;
        }
        CoreActionEffect::DistributeCounters { .. } => {
            super::core_action_counter_distribution::plan(game, source, action, sink)?;
        }

        CoreActionEffect::ReturnCraftedSource { source: paid_source } => { sink.requests.extend(super::craft::return_request(engine, source, paid_source)?); }
        CoreActionEffect::AttackingTokenBatchWithDelayedSacrifice { .. }
        | CoreActionEffect::CreateCopiesForEachOpponent { .. }
        | CoreActionEffect::CreationBatchWithDelayedEffect { .. } => {
            super::attacking_tokens::plan(game, source, action, sink)?;
        }
        CoreActionEffect::TokenCopyWithKeywordException { .. } => {
            super::token_copy_exceptions::plan(game, source, action, sink)?;
        }
        CoreActionEffect::BecomeCopy { .. } => {
            super::copy_effect::plan(engine, source, action, sink)?;
        }
        CoreActionEffect::DrainOpponentLife {
            players,
            controller,
            amount,
        } => {
            super::core_action_life_drain::plan(
                engine,
                players,
                *controller,
                *amount,
                sink.mutations,
            )?;
        }
        CoreActionEffect::TakeInitiative { player } => super::initiative::plan_take(game, *player, sink.mutations)?,
        CoreActionEffect::ReduceSpeed { player, amount, floor } => sink
            .mutations
            .extend(super::speed::reduce_event(engine, *player, *amount, *floor)),
        CoreActionEffect::IncreaseSpeed { player } => sink
            .mutations
            .extend(super::speed::increase_event(engine, *player)),
        CoreActionEffect::BecomeMonarch { player } => sink.mutations.extend(super::monarch::acquire(engine, *player)?),
        CoreActionEffect::TakeAbilityAction { ability } => {
            super::trigger_once_each_turn::take_action(engine, &source.source, source.controller, *ability, sink.mutations)?;
        }
        CoreActionEffect::MakeDayOrNight { night } => sink.mutations.extend(super::day_night::designate(engine.active_game(), *night)),
        CoreActionEffect::OpenAttraction { player, count } => {
            sink.requests
                .extend(super::attraction::open(engine, *player, *count)?);
        }
        CoreActionEffect::RecordGivenGift => {
            sink.mutations
                .push(crate::state::MagicEventKind::KeywordActionPerformed {
                    game: engine.address().game,
                    player: source.controller,
                    action: crate::state::PerformedKeywordAction::GiveGift,
                    amount: 0,
                    object: None,
                    other: None,
                });
        }
        CoreActionEffect::Planar { player, act } => {
            super::variant_deck::planar_action(
                engine,
                *player,
                *act,
                &source.source,
                (sink.mutations, &mut sink.requests),
                sink.library_edits,
            )?;
        }
        CoreActionEffect::PlanarDeck { player, cards, act } => {
            super::planar_deck::perform(
                engine,
                *player,
                cards,
                *act,
                sink.requests,
                sink.library_edits,
            )?;
        }
        CoreActionEffect::Ascend { player } => {
            super::ascend::plan(game, *player, sink.mutations)?;
        }
        CoreActionEffect::ZoneMoveWithTapState {
            target,
            destination,
            controller,
            tapped,
        } => {
            sink.requests.extend(super::zone_move::plan_with_tapped(
                engine,
                target,
                *destination,
                *controller,
                *tapped,
            )?);
        }
        CoreActionEffect::PlaceTargetInLibrary {
            target,
            destination,
            controller,
            edge,
        } => {
            if let Some(request) =
                super::zone_move::plan_in_owner_library(engine, target, *destination, *controller, *edge)?
            {
                if let Some(before_requests) = sink.before_requests.as_deref_mut() {
                    before_requests.push(vec![request]);
                } else {
                    sink.requests.push(request);
                }
            }
        }
        CoreActionEffect::PlaceTargetFromLibraryTop {
            target,
            destination,
            controller,
            from_top,
        } => {
            sink.requests.extend(super::zone_move::plan_from_library_top(
                engine,
                target,
                *destination,
                *controller,
                *from_top,
            )?);
        }
        CoreActionEffect::PositionAttachedObjectInLibrary { from_top } => {
            if let Some(object) = super::query::attached_object_for_reference(engine, &source.source)
                && engine.object(object).is_some_and(|state| matches!(&state.role, crate::state::ObjectRole::Permanent(permanent) if !permanent.phased_out))
                && let Some(owner) = engine.owner(object)
            {
                let destination = engine.location(crate::state::ZoneKind::Library, Some(owner));
                let length = engine.objects_in(destination).len();
                let position = u32::try_from(length.saturating_sub(from_top.saturating_sub(1) as usize))
                    .map_err(|_| EngineFault::InvalidResolutionEffect)?;
                sink.requests.push(crate::state::ZoneChangeRequest::move_to(
                    object,
                    engine.address().game,
                    destination,
                    crate::state::RegionPlacement::Position(position),
                    crate::state::ObjectRole::ZoneCard,
                ));
            }
        }
        CoreActionEffect::Phasing { target } => {
            if let TargetRef::Object(object) = target
                && engine.object(*object).is_some_and(|state| matches!(&state.role, crate::state::ObjectRole::Permanent(permanent) if !permanent.phased_out))
                && let Some(controller) = engine.controller(*object)
            {
                let staged = super::phasing::state_after(game, &source.source, sink.mutations)?;
                sink.mutations.extend(super::phasing::phase_out_until_next_turn_for_state(game, &staged, &[*object], controller)?);
            }
        }
        CoreActionEffect::PhaseOutAttachedObjectUntilNextUntap => {
            if let Some(object) = super::query::attached_object_for_reference(engine, &source.source)
                && engine.object(object).is_some_and(|state| matches!(&state.role, crate::state::ObjectRole::Permanent(permanent) if !permanent.phased_out))
                && let Some(controller) = engine.controller(object)
            {
                let staged = super::phasing::state_after(game, &source.source, sink.mutations)?;
                sink.mutations.extend(
                    super::phasing::phase_out_until_next_turn_for_state(
                        game,
                        &staged,
                        &[object],
                        controller,
                    )?,
                );
            }
        }
        CoreActionEffect::ChangeObjectOwner { target, owner } => sink
            .mutations
            .extend(super::object_owner::change(game, target, *owner)?),

        CoreActionEffect::DiscardRandom { player, count } => {
            super::core_action_plan::push_random_discard(sink.random_discards, *player, *count);
        }
        CoreActionEffect::ManifestCards {
            rule,
            objects,
            controller,
            tapped,
            under_owner,
        } => {
            let entry = super::manifest::Entry {
                controller: *controller,
                rule: *rule,
                tapped: *tapped,
                exile: false,
                under_owner: *under_owner,
            };
            super::manifest::plan(engine, objects, entry, sink)?;
        }
        CoreActionEffect::MergeMutatingSpell {
            source,
            target,
            over,
        } => {
            super::mutate::plan(game, engine, source, target, *over, sink.mutations)?;
        }
        CoreActionEffect::MeldObjects { source, partner, ability, controller, attacking } => {
            sink.conditional_zone_moves.extend(super::meld::plan(engine, source, partner, *ability, *controller, *attacking)?);
        }
        CoreActionEffect::Incubate {
            definition,
            controller,
            amount,
        } => {
            super::incubate::plan(game, source, sink, *definition, *controller, *amount)?;
        }
        CoreActionEffect::FlipObject { target } => {
            super::flip::push_mutation(engine, target, sink.mutations)?;
        }
        CoreActionEffect::TransformObject { target } => {
            if super::transform_guard::can_transform(engine, target)? {
                super::transform::push_mutation(engine, target, sink.mutations)?;
            }
        }
        CoreActionEffect::TurnFaceDown { target, profile } => {
            super::turn_face_down::plan(engine, target, *profile, sink.mutations)?;
        }
        CoreActionEffect::BecomeSaddled { target } => {
            super::saddle::plan(engine, target, sink.mutations)?;
        }
        CoreActionEffect::TransformThroughExile {
            target,
            under_owner,
        } => {
            sink.conditional_zone_moves
                .extend(super::exile_return_transformed::plan(
                    engine,
                    target,
                    source.controller,
                    *under_owner,
                )?);
        }
        CoreActionEffect::ReturnCardTransformed {
            target,
            controller,
            tapped,
            host,
        } => {
            sink.conditional_zone_moves
                .extend(super::exile_return_transformed::plan_from_graveyard(
                    engine,
                    target,
                    *controller,
                    *tapped,
                    host.as_ref(),
                )?);
        }
        CoreActionEffect::PairObjects { source, partner, controller } => {
            super::soulbond::plan(game, source, partner, *controller, sink.mutations)?;
        }
        CoreActionEffect::Renown { target, amount } => {
            super::counter_designation::plan(engine, target, *amount, (crate::state::RENOWNED_DESIGNATION, crate::state::RuleTag(702_112), crate::state::TypedValue::Bool(true)), sink.mutations)?;
        }
        CoreActionEffect::ClearObjectStatus { target, status } => {
            super::suspect::remove_status(engine, target, *status, sink.mutations)?;
        }
        CoreActionEffect::RemoveSuspectedObject { target } => {
            super::suspect::remove(engine, target, sink.mutations)?;
        }
        CoreActionEffect::SuspectObject { target } => {
            super::suspect::plan(engine, target, sink.mutations)?;
        }
        CoreActionEffect::Specialize { target, color } => {
            super::specialize::plan(engine, target, *color, sink.mutations)?;
        }
        CoreActionEffect::HarnessObject { target } => {
            super::permanent_designation::plan(
                super::permanent_designation::Mark::Harnessed,
                engine,
                target,
                sink.mutations,
            )?;
        }
        CoreActionEffect::SolveCase { target } => {
            super::case::plan(engine, target, sink.mutations)?;
        }
        CoreActionEffect::Monstrosity { target, amount } => {
            super::monstrosity::plan(engine, target, *amount, sink.mutations)?;
        }
        CoreActionEffect::ExertObject {
            target: TargetRef::Object(object),
            player,
        } => {
            super::exert::plan(engine, *object, *player, sink.mutations)?;
        }
        CoreActionEffect::PrepareObject { target } => {
            super::prepared::plan(
                &game.state,
                &game.pack,
                &game.characteristic_rules,
                target,
                sink.mutations,
            )?;
        }
        CoreActionEffect::TapTargetForManaValue {
            target,
            player,
            kind,
        } => plan_tap_target_for_mana_value(engine, source, target, *player, *kind, sink)?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn plan_tap_target_for_mana_value(
    engine: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    target: &TargetRef,
    player: PlayerId,
    kind: crate::state::ManaKind,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let TargetRef::Object(object) = target else {
        return Err(EngineFault::UnsupportedTeamTarget);
    };
    let mut taps = Vec::new();
    super::trigger_tapped::push_mutation(
        engine,
        source.source_plan,
        target,
        true,
        Some(source.controller),
        &mut taps,
    )?;
    let Some(tap) = taps.pop() else {
        return Ok(());
    };
    let amount = engine
        .object_reference_mana_value(&ObjectReference::Live(*object))
        .and_then(|value| u32::try_from(value.get()).ok())
        .ok_or(EngineFault::ManaAbilityEffect)?;
    sink.mutations.push(tap);
    if amount > 0 {
        sink.mutations
            .push(super::core_action_plan::resource_mutation(
                engine,
                source.source.clone(),
                player,
                kind,
                amount,
                source.mana_spend_restrictions,
            )?);
    }
    Ok(())
}
