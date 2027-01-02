//! Chooser-scoped object-choice continuation and temporary library inspection.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use super::{
    SemanticInspectedCard, SemanticObjectChoiceOrigin, SemanticPendingObjectChoice,
    SemanticPendingSubject, pending_subject,
};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::resolution_evaluation::same_read;
use crate::state::{EvaluationRequest, ObjectRole, RegionScope, VisibilityPolicy, ZoneKind};
use crate::{AnalysisHandle, CommandOrigin, MagicEngine, SimulationError};
use vizier_content_magic::CardDefId;
use vizier_core::ObjectId;
use vizier_rules::Operation;

#[path = "semantic_attached_restriction_choice.rs"]
mod attached_restrictions;

#[path = "semantic_random_block_choice.rs"]
mod random_blocks;

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
    closure: &mut super::Closure<'_>,
) -> Result<Option<SemanticPendingObjectChoice>, SimulationError> {
    use crate::game::resolution_evaluation::{draw_cast, exile_play};

    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::ObjectChoice { candidates, chosen } = &cursor.stage else {
        return Ok(None);
    };
    match cursor.subject {
        InFlightSubject::SpecialAction(_) => return random_blocks::export(engine, context, cursor),
        InFlightSubject::ActivatedAbility(_) => {
            return attached_restrictions::export(engine, context, cursor);
        }
        InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::ResolutionAbility(_)
        | InFlightSubject::ReturnEntry(_) => {}
        InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::TurnBoundary
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => return Ok(None),
    }
    let public_choice = draw_cast::instruction(engine).map_or_else(
        || {
            cursor.subject.object_opt().is_some_and(|object| {
                super::super::semantic_announcement_visibility::public_object_selection(
                    engine, object,
                )
            })
        },
        |request| !exile_play::private_offer(engine, request),
    );
    if (!public_choice
        && engine.decision_authority(cursor.decision_player) != Some(context.view.viewer))
        || engine.boundary_work.is_some()
        || cursor.meta.origin != CommandOrigin::Player
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
    {
        return Ok(None);
    }
    let origin = if cursor.evaluation.is_none() {
        SemanticObjectChoiceOrigin::Direct
    } else {
        let Some(origin) = evaluated_origin(engine, cursor, chosen) else {
            return Ok(None);
        };
        origin
    };
    let Some(mut subject) = pending_subject(cursor, context)? else {
        return Ok(None);
    };
    let destruction_choice = crate::game::resolution_evaluation::destruction::current_choice(
        engine,
        cursor.subject.object(),
    )
    .is_some();
    if (origin != SemanticObjectChoiceOrigin::Direct || destruction_choice)
        && let SemanticPendingSubject::ResolutionAbility(handle) = subject
        && matches!(
            engine
                .state
                .objects()
                .get(cursor.subject.object())
                .map(|row| &row.role),
            Some(ObjectRole::Spell(_))
        )
    {
        subject = SemanticPendingSubject::ResolutionSpell(handle);
    }
    // Search inspection grants membership. A top-library look also grants the
    // current order, but keeps the same recipient handles.
    let ordered_objects = cursor
        .subject
        .object_opt()
        .and_then(|object| {
            crate::game::library_top_reorder::current_inspected_library(engine, object)
                .map(|library| (library.controller, library.top, library.explicit_look))
                .or_else(|| {
                    crate::game::library_top_exile::current_inspected_order(engine, object)
                        .or_else(|| {
                            crate::game::plot_library::current_inspected_order(engine, object)
                        })
                        .map(|(controller, _, cards)| (controller, cards, false))
                })
        })
        .filter(|(controller, _, _)| *controller == cursor.decision_player)
        .map(|(_, cards, explicit_look)| (cards, explicit_look));
    // An offer to play can hold cards that its player looked at. Those cards
    // that the offer does not take stay known to that player (rule 701.20e).
    let looked_at = offered_library_cards(engine, cursor.decision_player);
    let retained_candidates = retained_candidates(engine, context, closure, origin, candidates)?;
    let Some(inspected) = inspect_candidates(
        engine,
        context,
        candidates,
        chosen,
        ordered_objects
            .as_ref()
            .map_or(looked_at.as_slice(), |(cards, _)| cards.as_slice()),
        &retained_candidates,
    )?
    else {
        return Ok(None);
    };
    if !inspected.is_empty() {
        let Some(subject_object) = cursor.subject.object_opt() else {
            return Ok(None);
        };
        let Some(mut expected) =
            inspected_candidates(engine, subject_object, cursor.decision_player, chosen)
        else {
            return Ok(None);
        };
        expected.sort_unstable();
        let mut offered = candidates.clone();
        offered.sort_unstable();
        if expected != offered {
            return Ok(None);
        }
    }
    let offers_a_set =
        crate::game::object_choice::offers_a_set(engine, cursor.subject.object(), chosen);
    let bind = |objects: &[ObjectId]| {
        objects
            .iter()
            .map(|object| context.bound_object(*object))
            .collect::<Result<Vec<_>, _>>()
    };
    let (mut candidates, chosen) = match (bind(candidates), bind(chosen)) {
        (Ok(candidates), Ok(chosen)) => (candidates, chosen),
        (Err(SimulationError::IncompleteKnowledge), _)
        | (_, Err(SimulationError::IncompleteKnowledge)) => return Ok(None),
        (Err(error), _) | (_, Err(error)) => return Err(error),
    };
    let explicit_look = origin == SemanticObjectChoiceOrigin::Direct
        && ordered_objects
            .as_ref()
            .is_some_and(|(cards, look)| *look && !cards.is_empty());
    let ordered_inspection = match ordered_objects {
        Some((objects, _)) => match bind(&objects) {
            Ok(handles) => handles,
            Err(SimulationError::IncompleteKnowledge) => return Ok(None),
            Err(error) => return Err(error),
        },
        None => Vec::new(),
    };
    // A typed object selection offers set membership. Procedures that expose
    // positional candidates keep their original order.
    if offers_a_set {
        candidates.sort_unstable();
    }
    Ok(Some(SemanticPendingObjectChoice {
        subject,
        origin,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        candidates,
        chosen,
        retained_candidates,
        inspected: inspected.into_values().collect(),
        ordered_inspection,
        explicit_look,
    }))
}

fn inspected_candidates(
    engine: &MagicEngine,
    subject_object: ObjectId,
    decision_player: vizier_core::PlayerId,
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    crate::game::library_search::current_candidates_with_chosen(engine, subject_object, chosen)
        .or_else(|| {
            chosen
                .is_empty()
                .then(|| {
                    crate::game::resolution_object_choice::current_library_choice(
                        engine,
                        subject_object,
                    )
                })?
                .filter(|(player, _)| *player == decision_player)
                .map(|(_, candidates)| candidates)
        })
        .or_else(|| {
            if !chosen.is_empty() {
                return None;
            }
            let (player, candidates, _) =
                crate::game::resolution_staged_spell::current_object_choice(
                    engine,
                    subject_object,
                )?;
            (player == decision_player).then_some(candidates)
        })
        .or_else(|| {
            (crate::game::library_top_reorder::decision_player(engine, subject_object)
                == Some(decision_player))
            .then(|| {
                crate::game::library_top_reorder::current_candidates(engine, subject_object, chosen)
            })
            .flatten()
        })
        .or_else(|| {
            (crate::game::library_top_exile::decision_player(engine, subject_object)
                == Some(decision_player))
            .then(|| {
                crate::game::library_top_exile::current_candidates(engine, subject_object, chosen)
            })
            .flatten()
        })
        .or_else(|| {
            (chosen.is_empty() && !offered_library_cards(engine, decision_player).is_empty())
                .then(|| {
                    crate::game::resolution_evaluation::draw_cast::current_candidates(
                        engine,
                        subject_object,
                    )
                })
                .flatten()
        })
        .or_else(|| {
            (chosen.is_empty()
                && crate::game::plot_library::decision_player(engine, subject_object)
                    == Some(decision_player))
            .then(|| crate::game::plot_library::current_candidates(engine, subject_object))
            .flatten()
        })
}

/// The cards in a library that the waiting offer of this player can take or
/// leave.
fn offered_library_cards(engine: &MagicEngine, player: vizier_core::PlayerId) -> Vec<ObjectId> {
    let query = engine.rules_query();
    crate::game::resolution_evaluation::draw_cast::instruction(engine)
        .filter(|request| request.offer.is_some() && request.player == player)
        .map_or_else(Vec::new, |request| {
            request
                .drawn
                .iter()
                .copied()
                .filter(|card| {
                    query
                        .object(*card)
                        .and_then(|state| query.active_game().regions.get(state.location.region))
                        .is_some_and(|region| region.kind == ZoneKind::Library)
                })
                .collect()
        })
}

fn inspect_candidates(
    engine: &MagicEngine,
    context: &Context,
    candidates: &[ObjectId],
    chosen: &[ObjectId],
    ordered: &[ObjectId],
    retained_candidates: &BTreeMap<AnalysisHandle, super::SemanticSnapshotHandle>,
) -> Result<Option<BTreeMap<AnalysisHandle, SemanticInspectedCard>>, SimulationError> {
    let query = engine.rules_query();
    let mut inspected = BTreeMap::new();
    let mut visible_library = None;
    for object in candidates.iter().chain(chosen).chain(ordered) {
        if !retained_candidates.is_empty()
            && context
                .bound_object(*object)
                .is_ok_and(|handle| retained_candidates.contains_key(&handle))
        {
            continue;
        }
        let state = query
            .object(*object)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let region = query
            .active_game()
            .regions
            .get(state.location.region)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let represented = region.visibility == VisibilityPolicy::Public
            || (region.kind == ZoneKind::Hand && represented_hand_card(context, *object));
        if !represented {
            let RegionScope::Player(owner) = region.scope else {
                return Ok(None);
            };
            if region.kind != ZoneKind::Library {
                return Ok(None);
            }
            let handle = match context.bound_object(*object) {
                Ok(handle) => handle,
                Err(SimulationError::IncompleteKnowledge) => return Ok(None),
                Err(error) => return Err(error),
            };
            let definition = engine
                .card_definition(*object)
                .ok_or(SimulationError::IncompleteKnowledge)?;
            if visible_library.is_none() {
                visible_library = Some(visible_library_cards(context)?);
            }
            if visible_library
                .as_ref()
                .and_then(|cards| cards.get(&handle))
                != Some(&definition)
            {
                return Ok(None);
            }
            inspected.insert(
                handle,
                SemanticInspectedCard {
                    handle,
                    definition,
                    owner,
                    depth: known_depth(engine, context.view.viewer, owner, *object)?,
                    perpetual: Vec::new(),
                },
            );
        }
    }
    Ok(Some(inspected))
}

fn retained_candidates(
    engine: &MagicEngine,
    context: &Context,
    closure: &mut super::Closure<'_>,
    origin: SemanticObjectChoiceOrigin,
    candidates: &[ObjectId],
) -> Result<BTreeMap<AnalysisHandle, super::SemanticSnapshotHandle>, SimulationError> {
    let mut retained = BTreeMap::new();
    if origin != SemanticObjectChoiceOrigin::EvaluatedSource {
        return Ok(retained);
    }
    for object in candidates {
        if engine.rules_query().object(*object).is_some() {
            continue;
        }
        let reference = crate::game::resolution_evaluation::source_reference(engine, *object)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let super::SemanticObjectReference::Snapshot(snapshot) = closure.reference(&reference)?
        else {
            return Err(SimulationError::IncompleteKnowledge);
        };
        retained.insert(context.bound_object(*object)?, snapshot);
    }
    Ok(retained)
}

/// The place of a card of a library, from the top, if the viewer knows it.
/// The root then binds the row to this card. A deeper card with the same
/// definition cannot take the place of a revealed one.
fn known_depth(
    engine: &MagicEngine,
    viewer: vizier_core::PlayerId,
    owner: vizier_core::PlayerId,
    object: ObjectId,
) -> Result<Option<u32>, SimulationError> {
    if !engine
        .rules_query()
        .object_knowledge(viewer, object)
        .contains(crate::state::KnowledgeMask::POSITION)
    {
        return Ok(None);
    }
    let library = engine.objects_in(engine.location(ZoneKind::Library, Some(owner)));
    library
        .iter()
        .rev()
        .position(|candidate| *candidate == object)
        .and_then(|depth| u32::try_from(depth).ok())
        .map(Some)
        .ok_or(SimulationError::IncompleteKnowledge)
}

pub(super) fn visible_library_cards(
    context: &Context,
) -> Result<BTreeMap<AnalysisHandle, CardDefId>, SimulationError> {
    let mut cards = BTreeMap::new();
    for zone in context
        .view
        .zones
        .iter()
        .filter(|zone| zone.kind == ZoneKind::Library)
    {
        for card in &zone.cards {
            let handle = context.handle(card.handle)?;
            if cards.insert(handle, card.definition).is_some() {
                return Err(SimulationError::InvalidObservation);
            }
        }
    }
    Ok(cards)
}

// A permitted hand already has rows in this same projection.
// Do not turn its object choice into a private library inspection.
pub(super) fn represented_hand_card(context: &Context, object: ObjectId) -> bool {
    context.bound_object(object).is_ok_and(|handle| {
        context
            .view
            .players
            .iter()
            .flat_map(|player| &player.hand)
            .chain(
                context
                    .view
                    .zones
                    .iter()
                    .filter(|zone| zone.kind == ZoneKind::Hand)
                    .flat_map(|zone| &zone.cards),
            )
            .any(|card| context.handle(card.handle) == Ok(handle))
    })
}

/// A card of a planar deck that the view shows. The deck is hidden, but its
/// revealed cards are rows of the recipient graph (rule 701.20a).
pub(super) fn represented_deck_card(context: &Context, object: ObjectId) -> bool {
    context.bound_object(object).is_ok_and(|handle| {
        context
            .view
            .zones
            .iter()
            .filter(|zone| zone.kind == ZoneKind::Command && zone.owner.is_some())
            .flat_map(|zone| &zone.cards)
            .any(|card| context.handle(card.handle) == Ok(handle))
    })
}

/// A dry production replay must recover the complete current evaluation.
/// No VM registers, private program cursor or hidden hand identities cross
/// this boundary; the recipient receives only its bound current choice.
fn evaluated_origin(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    chosen: &[ObjectId],
) -> Option<SemanticObjectChoiceOrigin> {
    let evaluation = cursor.evaluation.as_ref()?;
    if crate::game::resolution_evaluation::cipher::pending(engine, cursor.subject.object())
        && chosen.is_empty()
        && crate::game::resolution_evaluation::cipher::validate(engine, cursor).is_ok()
    {
        return Some(SemanticObjectChoiceOrigin::Direct);
    }
    if evaluation.requests.is_empty() {
        let rebuilt = crate::game::resolution_evaluation::destruction::rebuild(
            engine,
            cursor.subject.object_opt()?,
            chosen,
        )
        .ok()?;
        return (same_read(engine, &rebuilt, evaluation) && engine.validate_in_flight().is_ok())
            .then_some(SemanticObjectChoiceOrigin::Direct);
    }
    // A return from exile is an action of the rules. Its one question over
    // objects is what an entering copy copies.
    if matches!(cursor.subject, InFlightSubject::ReturnEntry(_)) {
        return (chosen.is_empty()
            && crate::game::resolution_evaluation::entry_copy::current(
                engine,
                cursor.subject.object(),
            )
            .is_some()
            && engine.validate_in_flight().is_ok())
        .then_some(SemanticObjectChoiceOrigin::EvaluatedEntryCopy);
    }
    if !matches!(cursor.subject, InFlightSubject::ResolutionAbility(_))
        || !matches!(
            engine
                .state
                .objects()
                .get(cursor.subject.object())
                .map(|row| &row.role),
            Some(ObjectRole::StackAbility(_) | ObjectRole::Spell(_))
        )
        || !cursor.spent_floating.is_empty()
        || cursor.mana_ability.is_some()
        || evaluation.requests.len() != 1
        || engine.validate_in_flight().is_err()
    {
        return None;
    }
    match evaluation.requests.front()? {
        EvaluationRequest::PerformBlight(_) => {
            let rebuilt = crate::game::resolution_evaluation::rebuild_blight_prefix(
                engine,
                cursor.subject.object(),
                cursor.decision_player,
            )
            .ok()?;
            (chosen.is_empty() && same_read(engine, &rebuilt, evaluation))
                .then_some(SemanticObjectChoiceOrigin::EvaluatedBlight)
        }
        EvaluationRequest::CloakSubset(player) => {
            let rebuilt = crate::game::resolution_evaluation::rebuild_cloak_subset(
                engine,
                cursor.subject.object(),
                *player,
                evaluation.mode_ordinal,
            )
            .ok()?;
            same_read(engine, &rebuilt, evaluation).then_some(
                SemanticObjectChoiceOrigin::EvaluatedCloakSubset {
                    mode_position: evaluation.mode_ordinal,
                },
            )
        }
        EvaluationRequest::DrawCast(_) => Some(SemanticObjectChoiceOrigin::EvaluatedDrawCast),
        EvaluationRequest::Populate(request) => {
            let rebuilt = crate::game::resolution_evaluation::rebuild_populate_prefix(
                engine,
                cursor.subject.object(),
                cursor.decision_player,
                request.remaining,
            )
            .ok()?;
            (chosen.is_empty()
                && crate::game::resolution_evaluation::same_pending(engine, &rebuilt, evaluation))
            .then_some(SemanticObjectChoiceOrigin::EvaluatedPopulate {
                remaining: request.remaining,
            })
        }
        EvaluationRequest::Discover(_) => {
            let rebuilt = crate::game::resolution_evaluation::rebuild_discover_direct(
                engine,
                cursor.subject.object(),
            )
            .ok()?;
            crate::game::resolution_evaluation::same_pending(engine, &rebuilt, evaluation)
                .then_some(SemanticObjectChoiceOrigin::Direct)
        }
        EvaluationRequest::SourceChoice(_)
            if chosen.is_empty()
                && super::evaluation_prefix::replayable_prefix(
                    engine,
                    evaluation,
                    |operation| matches!(operation, Operation::ApplyAction { .. }),
                ) =>
        {
            Some(SemanticObjectChoiceOrigin::EvaluatedSource)
        }
        EvaluationRequest::Discard(_) => {
            if evaluation.completed_vote.is_some() {
                crate::game::resolution_evaluation::voting_payoff::recover(
                    engine,
                    cursor.subject.object(),
                    evaluation,
                )
                .ok()?;
                return Some(SemanticObjectChoiceOrigin::EvaluatedDiscard);
            }
            let rebuilt = crate::game::resolution_evaluation::rebuild_discard_prefix(
                engine,
                cursor.subject.object(),
                cursor.decision_player,
            )
            .ok()?;
            (same_read(engine, &rebuilt, evaluation)
                || crate::game::resolution_evaluation::equivalent_region_card_pending(
                    engine, &rebuilt, evaluation,
                ))
            .then_some(SemanticObjectChoiceOrigin::EvaluatedDiscard)
        }
        EvaluationRequest::ConniveDiscard(_) => {
            let (program, _) = engine.pack.verified_program(evaluation.program)?;
            if crate::game::resolution_evaluation::looped_connive(program) {
                return crate::game::resolution_evaluation::recover_connive_prefix(
                    engine,
                    cursor.subject.object(),
                    evaluation,
                )
                .ok()
                .map(|occurrence| SemanticObjectChoiceOrigin::EvaluatedConnive { occurrence });
            }
            let rebuilt = crate::game::resolution_evaluation::rebuild_discard_prefix(
                engine,
                cursor.subject.object(),
                cursor.decision_player,
            )
            .ok()?;
            (same_read(engine, &rebuilt, evaluation)
                || crate::game::resolution_evaluation::equivalent_region_card_pending(
                    engine, &rebuilt, evaluation,
                ))
            .then_some(SemanticObjectChoiceOrigin::EvaluatedDiscard)
        }
        EvaluationRequest::LibraryMillWalk(_)
        | EvaluationRequest::ObjectCoinFlips(_)
        | EvaluationRequest::RandomHandLife(_) => {
            let rebuilt = crate::game::resolution_evaluation::rebuild_random_hand_life_prefix(
                engine,
                cursor.subject.object(),
                cursor.decision_player,
            )
            .ok()?;
            same_read(engine, &rebuilt, evaluation)
                .then_some(SemanticObjectChoiceOrigin::EvaluatedRandomHandLife)
        }
        EvaluationRequest::EntryInteger(_)
            if chosen.is_empty()
                && crate::game::resolution_evaluation::entry_copy::current(
                    engine,
                    cursor.subject.object(),
                )
                .is_some() =>
        {
            Some(SemanticObjectChoiceOrigin::EvaluatedEntryCopy)
        }
        EvaluationRequest::SourceChoice(_)
        | EvaluationRequest::EntryDevour(_)
        | EvaluationRequest::EntryInteger(_)
        | EvaluationRequest::BasicLandSearch(_)
        | EvaluationRequest::RegionCardMove(_)
        | EvaluationRequest::Proliferate(_)
        | EvaluationRequest::OutsideCard(_)
        | EvaluationRequest::ManaPayment(_)
        | EvaluationRequest::CounterPayment(_)
        | EvaluationRequest::ResourcePayment(_)
        | EvaluationRequest::Venture(_)
        | EvaluationRequest::AttackingCopies(_)
        | EvaluationRequest::ValueChoice(_)
        | EvaluationRequest::AdjustExistingCounters(_)
        | EvaluationRequest::Draw(_)
        | EvaluationRequest::Clash(_)
        | EvaluationRequest::Vote(_)
        | EvaluationRequest::ConniveCounter(_)
        | EvaluationRequest::ObjectSelection(_)
        | EvaluationRequest::Bidding(_)
        | EvaluationRequest::BoundedPlayerDraws(_)
        | EvaluationRequest::PublicLibraryPiles(_)
        | EvaluationRequest::CounterDistribution(_)
        | EvaluationRequest::StackCopy(_)
        | EvaluationRequest::Retarget(_)
        | EvaluationRequest::CounterChoice(_)
        | EvaluationRequest::SimultaneousSacrifice(_)
        | EvaluationRequest::PlayersObjectSelection(_)
        | EvaluationRequest::PhaseOutSubset(_)
        | EvaluationRequest::MiracleReveal { .. }
        | EvaluationRequest::Damage(_)
        | EvaluationRequest::CoordinatedLandSelection(_)
        | EvaluationRequest::LibraryTopChoice(_)
        | EvaluationRequest::Scry(_)
        | EvaluationRequest::CalledCoinSeries(_) => None,
    }
}
