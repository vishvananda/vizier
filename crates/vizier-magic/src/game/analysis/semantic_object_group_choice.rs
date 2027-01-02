//! Resolving multi-object choice with only recipient-bound candidate rows.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    Closure, SemanticInspectedCard, SemanticPendingObjectGroup, SemanticPendingSubject,
    SemanticPriorObjectGroup, pending_resolution_subject, pending_subject,
};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::game::query::RulesQuery;
use crate::game::resolution_evaluation::{selection_prefix, sorts_candidate_handles};
use crate::state::{RegionScope, VisibilityPolicy, ZoneKind};
use crate::{AnalysisHandle, CommandOrigin, MagicEngine, SimulationError};
use vizier_core::ObjectId;

#[path = "semantic_damage_recipient.rs"]
mod damage_recipient;

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
    closure: &mut Closure<'_>,
) -> Result<Option<SemanticPendingObjectGroup>, SimulationError> {
    if crate::game::resolution_evaluation::voting::pending(engine)
        || crate::game::resolution_evaluation::public_library_piles::current(engine).is_some()
    {
        return Ok(None);
    }
    if let Some(choice) = super::draw_group_choice::export(engine, context)? {
        return Ok(Some(choice));
    }
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::ObjectGroupChoice {
        source,
        kind,
        minimum,
        maximum,
        ordered,
        candidates,
    } = &cursor.stage
    else {
        return Ok(None);
    };
    // Only the authority gets an action. Both recipients can rebuild an
    // order among already revealed, positioned cards. bound_candidates
    // checks each visible handle and definition before export.
    let public_order = *ordered
        && *kind == crate::ObjectGroupChoiceKind::LibrarySelection
        && crate::game::resolution_evaluation::players_selection::orders_graveyard(engine);
    let public_reveal = cursor.evaluation.as_ref().is_some_and(|evaluation| {
        crate::game::resolution_evaluation::public_library_reveal(engine, evaluation)
    });
    // An entry exile asks as a cost does, so only its chooser sees it pend.
    let public_devour = crate::game::resolution_evaluation::devour::pending(engine)
        && *kind != crate::ObjectGroupChoiceKind::CostPayment
        && !crate::game::resolution_evaluation::devour::prospective_pending(cursor);
    let crafted = cursor.evaluation.as_ref().filter(|evaluation| {
        *kind == crate::ObjectGroupChoiceKind::LibrarySelection
            && crate::game::crafted_attack_selection::owns(engine, evaluation)
    });
    let sacrifice_slots = sacrifice_slots(engine, cursor, crafted)?;
    let resource = crate::game::resolution_evaluation::pending_resource_payment(engine);
    let foreign_amplify = *kind == crate::ObjectGroupChoiceKind::RevealHandCards
        && engine.decision_authority(cursor.decision_player) != Some(context.view.viewer);
    let foreign_resource =
        resource && engine.decision_authority(cursor.decision_player) != Some(context.view.viewer);
    let enlist = crate::game::enlist_attack::is_pending(engine, cursor);
    let combat = crate::game::combat_attack_payment::is_pending(engine, cursor)
        || crate::game::enlist_attack::is_pending(engine, cursor)
        || crate::game::exert_attack::is_pending(engine, cursor);
    let evidence = crate::game::collect_evidence_cast::pending(engine);
    let miracle = *kind == crate::ObjectGroupChoiceKind::MiracleReveal;
    // 903.9a at a turn boundary, 903.9b as an object resolves. Both are
    // public unless a commander is in a hidden zone.
    let commander = *kind == crate::ObjectGroupChoiceKind::CommanderReturn
        || *kind == crate::ObjectGroupChoiceKind::FaceUpHost
            && cursor.subject == InFlightSubject::TurnBoundary;
    let public_commander =
        commander && !crate::game::commander_redirect::names_hidden_card(engine, candidates);
    if !(evidence
        || (miracle && cursor.subject == InFlightSubject::TurnBoundary)
        || combat
        || commander
        || matches!(
            cursor.subject,
            InFlightSubject::ResolutionSpell(_) | InFlightSubject::ResolutionAbility(_)
        ))
        || (!resource
            && !public_commander
            && !public_order
            && !public_reveal
            && !cursor.evaluation.as_ref().is_some_and(|evaluation| {
                crate::game::resolution_evaluation::creature_types::piles::public_request(
                    engine, evaluation,
                )
            })
            && !public_devour
            && *kind != crate::ObjectGroupChoiceKind::PlayerOrPlaneswalker
            && engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
            && !crate::game::draw_return_choice::public(engine, cursor))
        || engine.boundary_work.is_some()
        || cursor.meta.origin != CommandOrigin::Player
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || (!cursor.discard_placement_selections.is_empty()
            && (cursor.evaluation.is_some()
                || combat
                || !matches!(cursor.subject, InFlightSubject::ResolutionSpell(object) | InFlightSubject::ResolutionAbility(object)
                    if crate::game::multiplayer_group_history::supports(engine, object))))
        || !cursor.rule_replacement_selections.is_empty()
        || engine.validate_in_flight_object_group(cursor).is_err()
    {
        return Ok(None);
    }
    if combat
        && (cursor.evaluation.is_some()
            || (!enlist && !cursor.object_group_selections.is_empty())
            || engine.validate_in_flight().is_err())
    {
        return Ok(None);
    }
    let combat_declaration = super::combat_declaration::export(engine, context)?;
    let resource_payment = if crate::game::resolution_evaluation::pending_resource_payment(engine) {
        Some(
            crate::game::resolution_evaluation::resource_payment_ordinal(
                engine,
                cursor.subject.object(),
                cursor
                    .evaluation
                    .as_ref()
                    .ok_or(SimulationError::InvalidObservation)?,
            )
            .map_err(|_| SimulationError::IncompleteKnowledge)?,
        )
    } else {
        None
    };
    let validated = resource_payment.is_some() || sacrifice_slots.is_some();
    let Some(evaluated) = evaluated_prefix(engine, cursor, *kind, enlist, validated)? else {
        return Ok(None);
    };
    // Direct families recheck the complete prior prefix against their shared
    // production planners before any permitted answer is exported.
    if !evaluated
        && !commander
        && !cursor.object_group_selections.is_empty()
        && !matches!(cursor.subject, InFlightSubject::ResolutionSpell(object) | InFlightSubject::ResolutionAbility(object)
            if crate::game::multiplayer_group_history::supports(engine, object))
    {
        return Ok(None);
    }
    let subject = if combat_declaration.is_some() {
        SemanticPendingSubject::CombatDeclaration
    } else {
        let Some(subject) = (if evaluated {
            pending_resolution_subject(engine, cursor, context)?
        } else {
            pending_subject(cursor, context)?
        }) else {
            return Ok(None);
        };
        subject
    };
    let query = engine.rules_query();
    let bind = |object| represented_handle(&query, context, object);
    let inspected = match inspected_library(engine, context, cursor.subject, candidates) {
        Ok(inspected) => inspected,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    let source = match source.map(bind).transpose() {
        Ok(source) => source,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    let candidates = if foreign_resource || foreign_amplify {
        &[][..]
    } else {
        candidates.as_slice()
    };
    let mut candidates = match bound_candidates(&query, context, candidates, inspected.is_empty()) {
        Ok(candidates) => candidates,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    if commander || (evaluated && sorts_candidate_handles(engine, *ordered)) {
        candidates.sort_unstable();
    }
    let completed_sacrifice_slots = completed_sacrifices(closure, sacrifice_slots)?;
    let prior = if crafted.is_some() {
        Vec::new()
    } else {
        match bound_prior(engine, context, cursor) {
            Ok(prior) => prior,
            Err(SimulationError::IncompleteKnowledge) => return Ok(None),
            Err(error) => return Err(error),
        }
    };
    Ok(Some(SemanticPendingObjectGroup {
        completed_sacrifice_slots,
        optional_sacrifice_or_damage: *kind == crate::ObjectGroupChoiceKind::SacrificePermanents
            && engine.pending_object_group_can_cancel(),
        mandatory_payment: *kind == crate::ObjectGroupChoiceKind::CostPayment
            && matches!(
                cursor.subject,
                InFlightSubject::ResolutionAbility(object)
                    if crate::game::resolution_object_payment::mandatory(engine.rules_query(), object)
            ),
        mode_position: cursor
            .evaluation
            .as_ref()
            .and_then(|evaluation| evaluation.mode_ordinal),
        resource_payment,
        subject,
        combat_declaration,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        source,
        kind: *kind,
        minimum: *minimum,
        maximum: if foreign_amplify { 0 } else { *maximum },
        ordered: *ordered,
        candidates,
        inspected,
        prior,
        prior_placements: super::placement_prefix::bound_prior(engine, context, cursor)?,
    }))
}

/// Recheck the resolution that waits on this group. `None` says that no
/// answer can be exported.
fn evaluated_prefix(
    engine: &MagicEngine,
    cursor: &crate::game::in_flight::InFlightAction,
    kind: crate::ObjectGroupChoiceKind,
    enlist: bool,
    validated: bool,
) -> Result<Option<bool>, SimulationError> {
    let evaluated = if enlist {
        crate::game::enlist_attack::validate(engine, cursor)
            .map_err(|_| SimulationError::InvalidObservation)?;
        true
    } else if crate::game::resolution_evaluation::commander::active(cursor) {
        if !crate::game::resolution_evaluation::commander::rebuilds(engine, cursor) {
            return Ok(None);
        }
        true
    } else if crate::game::resolution_evaluation::devour::pending(engine) {
        crate::game::resolution_evaluation::devour::public::validate_history(engine, cursor)
            .map_err(|_| SimulationError::InvalidObservation)?;
        true
    } else if validated {
        engine
            .validate_in_flight()
            .map_err(|_| SimulationError::InvalidObservation)?;
        true
    } else if cursor
        .evaluation
        .as_ref()
        .is_some_and(|evaluation| crate::game::milled_card_selection::owns(engine, evaluation))
    {
        engine
            .validate_in_flight()
            .map_err(|_| SimulationError::InvalidObservation)?;
        true
    } else if selection_prefix::matches_retained(engine, cursor)
        || super::voting_payoff::is_evaluated(engine, cursor)?
    {
        true
    } else if let Some(evaluation) = &cursor.evaluation {
        let rebuilt = crate::game::resolution_evaluation::rebuild_object_group_prefix(
            engine,
            cursor.subject.object(),
            cursor.decision_player,
            kind,
            &cursor.object_group_selections,
        )
        .map(|(evaluation, _)| evaluation)
        .ok();
        if rebuilt.as_ref().is_none_or(|rebuilt| {
            !crate::game::resolution_evaluation::equivalent_region_card_pending(
                engine, rebuilt, evaluation,
            )
        }) || engine.validate_in_flight().is_err()
        {
            return Ok(None);
        }
        true
    } else {
        false
    };
    Ok(Some(evaluated))
}

fn sacrifice_slots(
    engine: &MagicEngine,
    cursor: &crate::game::in_flight::InFlightAction,
    crafted: Option<&crate::state::ProgramEvaluation>,
) -> Result<
    Option<Vec<crate::game::resolution_evaluation::simultaneous_sacrifice::CompletedSlot>>,
    SimulationError,
> {
    Ok(if let Some(evaluation) = crafted {
        Some(
            crate::game::crafted_attack_selection::slots(
                engine,
                cursor.decision_player,
                evaluation,
            )
            .map_err(|_| SimulationError::InvalidObservation)?,
        )
    } else {
        crate::game::resolution_evaluation::simultaneous_sacrifice::retained_slots(cursor)
    })
}

fn inspected_library(
    engine: &MagicEngine,
    context: &Context,
    subject: InFlightSubject,
    candidates: &[ObjectId],
) -> Result<Vec<SemanticInspectedCard>, SimulationError> {
    let Some(object) = subject.object_opt() else {
        return Ok(Vec::new());
    };
    let Some((owner, expected)) =
        crate::game::target_hand_search::current_group_choice(engine, object)
            .map(|(player, candidates)| (player, candidates.to_vec()))
            .or_else(|| {
                crate::game::resolution_evaluation::basic_land_search_choice(engine, object)
            })
            .or_else(|| {
                crate::game::resolution_object_set_choice::current_library_choice(engine, object)
            })
            .or_else(|| {
                crate::game::resolution_evaluation::object_selection::current_library_choice(
                    engine, object,
                )
            })
    else {
        return Ok(Vec::new());
    };
    if expected != candidates {
        return Err(SimulationError::InvalidObservation);
    }
    let visible = super::object_choice::visible_library_cards(context)?;
    let query = engine.rules_query();
    let earlier =
        crate::game::resolution_evaluation::object_selection::earlier_library_picks(engine, object);
    let mut inspected = Vec::with_capacity(candidates.len() + earlier.len());
    for object in candidates.iter().chain(&earlier) {
        let state = query
            .object(*object)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let region = query
            .active_game()
            .regions
            .get(state.location.region)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        if region.scope != RegionScope::Player(owner) {
            return Err(SimulationError::InvalidObservation);
        }
        // A search of several zones also offers cards that the searcher sees
        // in their own zones; only the library cards are inspected.
        if matches!(region.kind, ZoneKind::Graveyard | ZoneKind::Hand) {
            continue;
        }
        if region.kind != ZoneKind::Library {
            return Err(SimulationError::InvalidObservation);
        }
        let handle = context.bound_object(*object)?;
        let definition = engine
            .card_definition(*object)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        if visible.get(&handle) != Some(&definition) {
            return Err(SimulationError::IncompleteKnowledge);
        }
        let depth = if query
            .object_knowledge(context.view.viewer, *object)
            .contains(crate::state::KnowledgeMask::POSITION)
        {
            let depth = region
                .loose_objects
                .iter()
                .rev()
                .position(|id| id == object)
                .ok_or(SimulationError::InvalidObservation)?;
            Some(u32::try_from(depth).map_err(|_| SimulationError::WorkBudget)?)
        } else {
            None
        };
        inspected.push(SemanticInspectedCard {
            handle,
            definition,
            owner,
            depth,
            perpetual: Vec::new(),
        });
    }
    inspected.sort_unstable_by_key(|card| card.handle);
    if inspected
        .windows(2)
        .any(|pair| pair[0].handle == pair[1].handle)
    {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(inspected)
}

pub(super) fn bound_prior(
    engine: &MagicEngine,
    context: &Context,
    cursor: &crate::game::in_flight::InFlightAction,
) -> Result<Vec<SemanticPriorObjectGroup>, SimulationError> {
    if cursor.object_group_selections.is_empty() {
        return Ok(Vec::new());
    }
    if cursor.object_group_selections.len() > 64 {
        return Err(SimulationError::InvalidObservation);
    }
    let players = if crate::game::enlist_attack::is_pending(engine, cursor) {
        crate::game::enlist_attack::validate(engine, cursor)
            .map_err(|_| SimulationError::InvalidObservation)?;
        vec![cursor.decision_player; cursor.object_group_selections.len()]
    } else if crate::game::entry_exile::is_pending(engine) {
        crate::game::entry_exile::validate(engine, cursor)
            .map_err(|_| SimulationError::InvalidObservation)?;
        vec![cursor.decision_player]
    } else if crate::game::resolution_evaluation::pending_resource_payment(engine) {
        engine
            .validate_in_flight()
            .map_err(|_| SimulationError::InvalidObservation)?;
        vec![cursor.decision_player; cursor.object_group_selections.len()]
    } else if crate::game::resolution_evaluation::devour::pending(engine) {
        crate::game::resolution_evaluation::devour::public::validate_history(engine, cursor)
            .map_err(|_| SimulationError::InvalidObservation)?
    } else if crate::game::commander_redirect::pending_choice(engine).is_some() {
        crate::game::commander_redirect::answered_players(engine, cursor)
            .ok_or(SimulationError::IncompleteKnowledge)?
    } else if cursor.evaluation.is_some() {
        let InFlightStage::ObjectGroupChoice { kind, .. } = &cursor.stage else {
            return Err(SimulationError::IncompleteKnowledge);
        };
        let (evaluation, players) =
            crate::game::resolution_evaluation::rebuild_object_group_prefix(
                engine,
                cursor.subject.object(),
                cursor.decision_player,
                *kind,
                &cursor.object_group_selections,
            )
            .map_err(|_| SimulationError::IncompleteKnowledge)?;
        if cursor.evaluation.as_ref().is_none_or(|retained| {
            !crate::game::resolution_evaluation::equivalent_region_card_pending(
                engine,
                &evaluation,
                retained,
            )
        }) {
            return Err(SimulationError::InvalidObservation);
        }
        players
    } else {
        let (InFlightSubject::ResolutionSpell(spell) | InFlightSubject::ResolutionAbility(spell)) =
            cursor.subject
        else {
            return Err(SimulationError::IncompleteKnowledge);
        };
        crate::game::multiplayer_group_history::prior_players(engine, spell)
            .ok_or(SimulationError::IncompleteKnowledge)?
    };
    if players.len() != cursor.object_group_selections.len() {
        return Err(SimulationError::InvalidObservation);
    }
    let query = engine.rules_query();
    let bind = |object| represented_handle(&query, context, object);
    // Players who choose cards in their own hands for one later instruction
    // do not show them before it (rule 101.4a).
    let waiting = cursor
        .evaluation
        .as_ref()
        .filter(|_| crate::game::resolution_evaluation::players_selection::pending(engine));
    cursor
        .object_group_selections
        .iter()
        .zip(players)
        .filter(|(selection, player)| {
            // The answer about a commander in a hidden zone tells that the
            // card is there.
            if selection.choice.kind == crate::ObjectGroupChoiceKind::CommanderReturn {
                return engine.decision_authority(*player) == Some(context.view.viewer)
                    || !crate::game::commander_redirect::names_hidden_card(
                        engine,
                        &selection.choice.candidates,
                    );
            }
            if let Some(evaluation) = waiting {
                !crate::game::resolution_evaluation::players_selection::concealed(
                    engine,
                    evaluation,
                    context.view.viewer,
                    *player,
                    selection.choice.ordered,
                )
            } else {
                cursor.evaluation.is_some()
                    || !crate::game::multiplayer_group_history::concealed_hand_choice(
                        engine,
                        context.view.viewer,
                        *player,
                        &selection.choice,
                    )
            }
        })
        .map(|(selection, decision_player)| {
            let choice = &selection.choice;
            let concealed = choice.kind == crate::ObjectGroupChoiceKind::RevealHandCards
                && engine.decision_authority(decision_player) != Some(context.view.viewer);
            Ok(SemanticPriorObjectGroup {
                decision_player,
                source: choice.source.map(bind).transpose()?,
                kind: choice.kind,
                minimum: choice.minimum,
                maximum: if concealed { 0 } else { choice.maximum },
                ordered: choice.ordered,
                candidates: choice
                    .candidates
                    .iter()
                    .filter(|_| !concealed)
                    .copied()
                    .map(bind)
                    .collect::<Result<_, _>>()?,
                selected: selection
                    .objects
                    .iter()
                    .filter(|_| !concealed)
                    .copied()
                    .map(bind)
                    .collect::<Result<_, _>>()?,
            })
        })
        .collect()
}

pub(super) fn represented_handle(
    query: &RulesQuery<'_>,
    context: &Context,
    object: ObjectId,
) -> Result<AnalysisHandle, SimulationError> {
    let state = query
        .object(object)
        .ok_or(SimulationError::IncompleteKnowledge)?;
    let region = query
        .active_game()
        .regions
        .get(state.location.region)
        .ok_or(SimulationError::IncompleteKnowledge)?;
    let positioned_library = region.kind == ZoneKind::Library
        && context.bound_object(object).is_ok_and(|handle| {
            query.card_definition(object).is_some_and(|definition| {
                super::object_choice::visible_library_cards(context)
                    .is_ok_and(|cards| cards.get(&handle) == Some(&definition))
            })
        });
    let represented = positioned_library
        || (region.kind == ZoneKind::Hand
            && super::object_choice::represented_hand_card(context, object))
        || (region.kind == ZoneKind::Command
            && super::object_choice::represented_deck_card(context, object));
    if region.visibility != VisibilityPolicy::Public && !represented {
        return Err(SimulationError::IncompleteKnowledge);
    }
    context.bound_object(object)
}

fn bound_candidates(
    query: &RulesQuery<'_>,
    context: &Context,
    candidates: &[ObjectId],
    represented: bool,
) -> Result<Vec<AnalysisHandle>, SimulationError> {
    candidates
        .iter()
        .copied()
        .map(|object| {
            if represented {
                represented_handle(query, context, object)
            } else {
                context.bound_object(object)
            }
        })
        .collect()
}

fn completed_sacrifices(
    closure: &mut Closure<'_>,
    sacrifice_slots: Option<
        Vec<crate::game::resolution_evaluation::simultaneous_sacrifice::CompletedSlot>,
    >,
) -> Result<Vec<crate::SemanticCompletedSacrificeSlot>, SimulationError> {
    sacrifice_slots
        .into_iter()
        .flatten()
        .map(|(player, role, answer)| {
            Ok(crate::SemanticCompletedSacrificeSlot {
                player,
                role,
                selected: answer
                    .selected
                    .as_ref()
                    .map(|reference| closure.reference(reference))
                    .transpose()?,
                newly_eligible: answer
                    .newly_eligible
                    .into_iter()
                    .map(|snapshot| {
                        match closure
                            .reference(&crate::state::ObjectReference::LastKnown(snapshot))?
                        {
                            crate::SemanticObjectReference::Snapshot(handle) => Ok(handle),
                            crate::SemanticObjectReference::Present(_) => {
                                Err(SimulationError::InvalidObservation)
                            }
                        }
                    })
                    .collect::<Result<_, _>>()?,
            })
        })
        .collect::<Result<Vec<_>, SimulationError>>()
}
