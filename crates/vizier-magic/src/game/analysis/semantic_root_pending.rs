#![forbid(clippy::wildcard_enum_match_arm)]
//! Rebuilds the supported recipient-permitted suspended decisions on a fresh
//! root. Their private command and transaction fences are allocated locally.

use std::collections::{BTreeMap, BTreeSet};

use crate::game::in_flight::{
    InFlightAction, InFlightStage, InFlightSubject, ObjectGroupSelection, RuleReplacementSelection,
    SuspendedManaAbility,
};
use crate::state::LastKnownId;
use crate::state::{ObjectReference, StackChoices, TargetRef};
use crate::{
    AbilityActivation, AnalysisHandle, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine,
    MagicOutcome, ManaAbilityActivation, PendingModeDecision, PendingTargetGroup,
    SemanticObjectChoiceOrigin, SemanticObjectReference, SemanticObjectReferences,
    SemanticPendingManaAbilityChoice, SemanticPendingModes, SemanticPendingObjectChoice,
    SemanticPendingObjectGroup, SemanticPendingSubject, SemanticPendingTapState,
    SemanticPendingTargets, SemanticPendingTextWord, SemanticPendingTurnReplacement,
    SemanticPendingVariables, SemanticPriorObjectGroup, SemanticReferenceGraph,
    SemanticReferenceTarget, SemanticSuspendedManaAbility, SimulationError, StoredOutcome, Target,
    TriggeredManaSelection,
};
use vizier_core::{ActorId, ClientCommandId, ObjectId, PlayerId};

#[path = "semantic_root_pending_untap.rs"]
mod untap;
use untap::{restore_constrained_untap, restore_optional_untap};

#[path = "semantic_root_pending_subject.rs"]
mod cast_subject;
#[path = "semantic_root_pending_cloak_subset.rs"]
mod cloak_subset;
use cast_subject::{entry_question_subject, restore_cast_form, restore_subject};

#[path = "semantic_root_pending_blight.rs"]
mod blight;
#[path = "semantic_root_pending_clash.rs"]
mod clash;
#[path = "semantic_root_pending_cleanup.rs"]
mod cleanup_discard;
#[path = "semantic_root_pending_coin_flip.rs"]
mod coin_flip;
#[path = "semantic_root_pending_combat_group.rs"]
mod combat_group;
#[path = "semantic_root_pending_commander_return.rs"]
mod commander_return;
#[path = "semantic_root_pending_component.rs"]
mod component_choice;
#[path = "semantic_root_pending_coordinated_group.rs"]
mod coordinated_group;
#[path = "semantic_root_pending_damage.rs"]
mod damage_order;
#[path = "semantic_root_pending_death_replacement.rs"]
mod death_replacement;
#[path = "semantic_root_pending_destruction_protection.rs"]
mod destruction_protection;
#[path = "semantic_root_pending_devour.rs"]
mod devour;
#[path = "semantic_root_pending_discard_placement.rs"]
mod discard_placement;
pub(super) use discard_placement::install_revealed_hand as install_revealed_discard_hand;
#[path = "semantic_root_pending_draw_group.rs"]
mod draw_group;
#[path = "semantic_root_pending_draw.rs"]
mod draw_replacement;
#[path = "semantic_root_pending_entry_values.rs"]
mod entry_values;
#[path = "semantic_root_pending_discard.rs"]
mod evaluated_discard;
#[path = "semantic_root_pending_legend_rule.rs"]
mod legend_rule;
#[path = "semantic_root_pending_library_top.rs"]
mod library_top;
#[path = "semantic_root_pending_milled_selection.rs"]
mod milled_selection;
pub(super) use library_top::stage_ordered_observation;
#[path = "semantic_root_pending_life_gain.rs"]
mod life_gain_replacement;
#[path = "semantic_root_pending_miracle.rs"]
mod miracle;
#[path = "semantic_root_pending_multiplayer_group.rs"]
mod multiplayer_group;
#[path = "semantic_root_pending_object_choice.rs"]
mod object_choice;
#[path = "semantic_root_pending_opening.rs"]
mod opening_bottom;
#[path = "semantic_root_pending_payment.rs"]
mod payment;
#[path = "semantic_root_pending_payment_offers.rs"]
mod payment_offers;
#[path = "semantic_root_pending_phase_out.rs"]
mod phase_out;
#[path = "semantic_root_pending_players_selection.rs"]
mod players_selection;
#[path = "semantic_root_pending_populate.rs"]
mod populate;
#[path = "semantic_root_pending_proliferate.rs"]
mod proliferate;
#[path = "semantic_root_pending_library_piles.rs"]
mod public_library_piles;
#[path = "semantic_root_pending_random_blocks.rs"]
mod random_blocks;
#[path = "semantic_root_pending_random_hand_life.rs"]
mod random_hand_life;
#[path = "semantic_root_selection_group.rs"]
mod selection_group;
#[path = "semantic_root_pending_voting.rs"]
mod voting;
#[path = "semantic_root_voting_payoff_group.rs"]
mod voting_payoff_group;
use venture::resource_payment;
#[path = "semantic_root_pending_source.rs"]
mod source_choice;
#[path = "semantic_root_pending_venture.rs"]
pub(in crate::game::analysis) mod venture;
pub(super) use source_choice::bind_retained_sources;
#[path = "semantic_root_pending_targets.rs"]
mod target_choice;
#[path = "semantic_root_pending_value.rs"]
mod value_choice;

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    snapshots: &BTreeMap<crate::SemanticSnapshotHandle, LastKnownId>,
    players: &[PlayerId],
    hypothesis: &crate::SemanticRootHypothesis,
) -> Result<(), SimulationError> {
    if hypothesis.milled_selection_receipt.is_some() && graph.pending_object_group.is_none() {
        return Err(SimulationError::InvalidObservation);
    }
    let mill_seed = if graph.pending_object_group.is_none() {
        mill_entry_seed(engine, graph, bindings, hypothesis)?
    } else {
        None
    };
    // A recorded entry question replaces any other seed of its evaluation.
    let entry_seed = graph.recorded_entry_seed(engine, bindings)?.or(mill_seed);
    if !graph.pending_batch_optional_payment_answers.is_empty()
        && !graph
            .pending_object_group
            .as_ref()
            .is_some_and(|choice| choice.optional_sacrifice_or_damage)
        && !graph.pending_damage_order.as_ref().is_some_and(|choice| {
            matches!(
                choice.subject,
                crate::SemanticDamageOrderSubject::AbilityPayment { .. }
            )
        })
    {
        return Err(SimulationError::InvalidObservation);
    }
    if let Some(source) = &graph.draw_cast_source {
        let meta = pending_meta(engine, source.command_player);
        crate::game::analysis::semantic_draw_cast_source::restore(engine, graph, bindings, meta)?;
    }
    if !hypothesis.concealed_group_answers.is_empty()
        || !hypothesis.concealed_discard_placements.is_empty()
    {
        let subject = graph
            .pending_object_group
            .as_ref()
            .map(|choice| choice.subject)
            .or_else(|| {
                graph
                    .pending_discard_placement
                    .as_ref()
                    .filter(|choice| {
                        choice.origin == crate::SemanticDiscardPlacementOrigin::Legacy
                            && choice.random_count == 0
                    })
                    .map(|choice| choice.subject)
            })
            .ok_or(SimulationError::InvalidHypothesis)?;
        let (InFlightSubject::ResolutionSpell(spell) | InFlightSubject::ResolutionAbility(spell)) =
            restore_subject(engine, graph, bindings, subject)?
        else {
            return Err(SimulationError::InvalidHypothesis);
        };
        if !crate::game::multiplayer_group_history::supports(engine, spell)
            && !crate::game::resolution_evaluation::players_selection::supports(engine, spell)
        {
            return Err(SimulationError::InvalidHypothesis);
        }
    }
    if let Some(choice) = &graph.pending_voting {
        voting::restore(engine, graph, bindings, snapshots, players, choice)?;
    }
    if let Some(choice) = &graph.pending_clash {
        clash::restore(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_public_library_piles {
        public_library_piles::restore(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_venture {
        venture::restore(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_proliferate {
        proliferate::restore(engine, graph, bindings, players, choice)?;
    }
    if let Some(modes) = &graph.pending_modes {
        restore_modes(engine, graph, bindings, snapshots, players, modes)?;
    }
    if let Some(values) = &graph.pending_entry_values {
        entry_values::restore_entry_values(
            engine,
            graph,
            bindings,
            players,
            values,
            entry_seed.clone(),
        )?;
    }
    if let Some(payment) = &graph.pending_payment {
        payment::restore(engine, graph, bindings, snapshots, players, payment)?;
    }
    if let Some(variables) = &graph.pending_variables {
        restore_variables(
            engine,
            graph,
            bindings,
            snapshots,
            players,
            variables,
            entry_seed.clone(),
        )?;
    }
    if let Some(targets) = &graph.pending_targets {
        target_choice::restore(
            engine, graph, bindings, snapshots, players, targets, entry_seed,
        )?;
    }
    if let Some(choice) = &graph.pending_object_choice {
        object_choice::restore(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_object_group {
        restore_object_group(
            engine, graph, bindings, snapshots, players, choice, hypothesis,
        )?;
    }
    if let Some(choice) = &graph.pending_text_word {
        restore_text_word(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_tap_state {
        restore_tap_state(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_mana_ability_choice {
        restore_mana_ability_choice(engine, graph, bindings, players, choice)?;
    }
    if let Some(order) = &graph.pending_trigger_order {
        restore_trigger_order(engine, graph, players, order)?;
    }
    if let Some(choice) = &graph.pending_optional_untap {
        restore_optional_untap(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_constrained_untap {
        restore_constrained_untap(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_turn_replacement {
        restore_turn_replacement(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_opening_bottom {
        opening_bottom::restore(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_coin_flip {
        coin_flip::restore(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_component_choice {
        component_choice::restore(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_damage_order {
        damage_order::restore(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_death_replacement {
        death_replacement::restore(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_destruction_protection {
        destruction_protection::restore(
            engine,
            graph,
            bindings,
            players,
            choice,
            hypothesis.object_coin_receipt.as_ref(),
        )?;
    } else if hypothesis.object_coin_receipt.is_some() {
        return Err(SimulationError::InvalidHypothesis);
    }
    if let Some(choice) = &graph.pending_life_gain_replacement {
        life_gain_replacement::restore(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_draw_replacement {
        draw_replacement::restore(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_legend_rule {
        legend_rule::restore(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_cleanup_discard {
        cleanup_discard::restore(engine, graph, bindings, players, choice)?;
    }
    if let Some(choice) = &graph.pending_value_choice {
        value_choice::restore(
            engine,
            graph,
            bindings,
            players,
            choice,
            hypothesis.called_coin_receipt.as_ref(),
        )?;
    } else if hypothesis.called_coin_receipt.is_some() {
        return Err(SimulationError::InvalidObservation);
    }
    if let Some(choice) = &graph.pending_discard_placement {
        discard_placement::restore(engine, graph, bindings, players, choice, hypothesis)?;
    }
    Ok(())
}

pub(super) fn install_random_hand_reveal(
    setup: &mut crate::game::semantic_setup::SemanticSetup,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    random_hand_life::install_reveal(setup, graph, bindings)
}

fn restore_turn_replacement(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingTurnReplacement,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || choice.turn_replacements.len() > 64
        || choice.options.is_empty()
        || choice.options.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
    {
        return Err(Error::InvalidObservation);
    }
    let bind = |handle| bound_battlefield(graph, bindings, handle);
    let cleanup = cleanup_discard::restore_prior(
        engine,
        graph,
        bindings,
        &choice.prior_cleanup,
        choice.hidden_cleanup_discard_count,
    )?;
    let replacements =
        restore_turn_replacements(engine, &choice.turn_replacements, &cleanup, &bind)?;
    let (proposal, options) = crate::game::skip_replacement::current_turn_choice(
        engine,
        crate::game::skip_replacement::TurnAnswers {
            replacements: &replacements,
            cleanup: &cleanup,
        },
    )
    .ok_or(Error::InvalidObservation)?;
    if options.len() != choice.options.len()
        || options
            .iter()
            .zip(&choice.options)
            .any(|(option, handle)| bind(*handle) != option.source.ok_or(Error::InvalidObservation))
    {
        return Err(Error::InvalidObservation);
    }
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_replacement_choice(
        &engine.state,
        meta,
        choice.decision_player,
        InFlightSubject::TurnBoundary,
        proposal,
        options.clone(),
    )
    .map_err(|_| Error::InvalidObservation)?;
    cursor.rule_replacement_selections = replacements;
    cursor.object_group_selections = cleanup;
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let cursor = engine.in_flight.as_ref().expect("validated cursor");
    let pending = crate::PendingReplacementDecision {
        id: cursor.decision,
        player: choice.decision_player,
        authority: graph.viewer,
        expected_revision: cursor.decision_revision,
        options,
    };
    record_pending(engine, meta, MagicOutcome::SuspendedReplacement(pending));
    Ok(())
}

fn bound_battlefield(
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    handle: AnalysisHandle,
) -> Result<ObjectId, SimulationError> {
    if !graph.battlefield.iter().any(|row| row.handle == handle) {
        return Err(SimulationError::InvalidObservation);
    }
    bindings
        .get(&handle)
        .copied()
        .ok_or(SimulationError::InvalidObservation)
}

/// A permanent, or a card of the viewer's hand or graveyard: only those are
/// bound and can have a mana ability (rule 605.3a).
fn bound_mana_source(
    engine: &MagicEngine,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    handle: AnalysisHandle,
) -> Result<ObjectId, SimulationError> {
    bindings
        .get(&handle)
        .copied()
        .filter(|object| {
            engine.is_zone_card(*object)
                || engine.source_ability_zone(*object) == Some(crate::state::ZoneKind::Battlefield)
        })
        .ok_or(SimulationError::InvalidObservation)
}

fn restore_turn_replacements(
    engine: &MagicEngine,
    sources: &[Option<AnalysisHandle>],
    cleanup: &[ObjectGroupSelection],
    bind: &impl Fn(AnalysisHandle) -> Result<ObjectId, SimulationError>,
) -> Result<Vec<RuleReplacementSelection>, SimulationError> {
    let mut replacements = Vec::with_capacity(sources.len());
    for selected in sources {
        let (proposal, options) = crate::game::skip_replacement::current_turn_choice(
            engine,
            crate::game::skip_replacement::TurnAnswers {
                replacements: &replacements,
                cleanup,
            },
        )
        .ok_or(SimulationError::InvalidObservation)?;
        let selected = selected
            .map(|handle| {
                let source = bind(handle)?;
                options
                    .iter()
                    .copied()
                    .find(|option| option.source == Some(source))
                    .ok_or(SimulationError::InvalidObservation)
            })
            .transpose()?;
        replacements.push(RuleReplacementSelection {
            proposal,
            selected,
            applied_program: None,
        });
    }
    Ok(replacements)
}

fn restore_trigger_order(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    players: &[PlayerId],
    order: &crate::SemanticPendingTriggerOrder,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&order.command_player)
        || !players.contains(&order.decision_player)
        || engine
            .decision_authority(order.decision_player)
            .is_none_or(|authority| {
                authority != graph.viewer
                    && !crate::game::loss_replacement::public_order(graph, Some(&engine.pack))
            })
        || order.queued.len() < 2
    {
        return Err(Error::InvalidObservation);
    }
    let meta = pending_meta(engine, order.command_player);
    let Some(cursor) = engine.in_flight.as_mut() else {
        return Err(Error::InvalidObservation);
    };
    if !matches!(cursor.stage, InFlightStage::TriggerOrder { .. })
        || cursor.decision_player != order.decision_player
    {
        return Err(Error::InvalidObservation);
    }
    cursor.meta = meta;
    cursor.refresh_hash();
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let pending = engine
        .pending_trigger_order_decision()
        .ok_or(Error::InvalidObservation)?;
    if pending.player != order.decision_player {
        return Err(Error::InvalidObservation);
    }
    let batch = engine
        .batches
        .last()
        .cloned()
        .ok_or(Error::InvalidObservation)?;
    record_pending(engine, meta, MagicOutcome::Committed(batch));
    Ok(())
}

fn validate_object_group_prefix(
    engine: &MagicEngine,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingObjectGroup,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let crafted_receipt_shape = choice.kind == crate::ObjectGroupChoiceKind::LibrarySelection
        && matches!(choice.subject, SemanticPendingSubject::ResolutionAbility(id) if choice.source == Some(id));
    if !choice.completed_sacrifice_slots.is_empty()
        && ((!crafted_receipt_shape
            && (choice.kind != crate::ObjectGroupChoiceKind::SacrificePermanents
                || !matches!(choice.subject, SemanticPendingSubject::ResolutionSpell(_))))
            || choice.optional_sacrifice_or_damage
            || choice.mandatory_payment
            || choice.resource_payment.is_some()
            || !choice.prior.is_empty()
            || !choice.prior_placements.is_empty())
    {
        return Err(Error::InvalidObservation);
    }
    if choice.mandatory_payment
        && (choice.kind != crate::ObjectGroupChoiceKind::CostPayment
            || !matches!(choice.subject, SemanticPendingSubject::ResolutionAbility(_)))
    {
        return Err(Error::InvalidObservation);
    }
    if choice.optional_sacrifice_or_damage
        && (choice.kind != crate::ObjectGroupChoiceKind::SacrificePermanents
            || !matches!(choice.subject, SemanticPendingSubject::ResolutionAbility(_))
            || choice.resource_payment.is_some()
            || choice.combat_declaration.is_some())
    {
        return Err(Error::InvalidObservation);
    }
    if choice.resource_payment.is_some()
        && (choice.kind != crate::ObjectGroupChoiceKind::SacrificePermanents
            || choice.combat_declaration.is_some()
            || !choice.prior_placements.is_empty()
            || !choice.inspected.is_empty())
    {
        return Err(Error::InvalidObservation);
    }
    if !choice.prior_placements.is_empty() {
        let (SemanticPendingSubject::ResolutionSpell(handle)
        | SemanticPendingSubject::ResolutionAbility(handle)) = choice.subject
        else {
            return Err(Error::InvalidObservation);
        };
        let object = *bindings.get(&handle).ok_or(Error::InvalidObservation)?;
        if !crate::game::multiplayer_group_history::supports(engine, object) {
            return Err(Error::InvalidObservation);
        }
    }
    Ok(())
}

fn restore_object_group(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    snapshots: &BTreeMap<crate::SemanticSnapshotHandle, LastKnownId>,
    players: &[PlayerId],
    choice: &SemanticPendingObjectGroup,
    hypothesis: &crate::SemanticRootHypothesis,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    validate_object_group_prefix(engine, bindings, choice)?;
    if !players.contains(&choice.command_player) || !players.contains(&choice.decision_player) {
        return Err(Error::InvalidObservation);
    }
    if choice.subject == SemanticPendingSubject::CombatDeclaration {
        if engine.decision_authority(choice.decision_player) != Some(graph.viewer) {
            return Err(Error::InvalidObservation);
        }
        return combat_group::restore(engine, graph, bindings, choice);
    }
    if choice.combat_declaration.is_some() {
        return Err(Error::InvalidObservation);
    }
    // 903.9b asks while an object resolves; the generic choice restores it.
    if choice.kind == crate::ObjectGroupChoiceKind::FaceUpHost
        || choice.kind == crate::ObjectGroupChoiceKind::CommanderReturn
            && choice.subject == SemanticPendingSubject::TurnBoundary
    {
        return commander_return::restore(engine, bindings, choice);
    }
    if engine.decision_authority(choice.decision_player) == Some(graph.viewer)
        && draw_group::restore(engine, graph, bindings, choice)?
    {
        return Ok(());
    }
    if miracle::restore(engine, graph, bindings, choice)? {
        return Ok(());
    }
    let subject = restore_subject(engine, graph, bindings, choice.subject)?;
    if !matches!(
        subject,
        InFlightSubject::Cast(_)
            | InFlightSubject::CastBack(_)
            | InFlightSubject::ResolutionSpell(_)
            | InFlightSubject::ResolutionAbility(_)
    ) {
        return Err(Error::InvalidObservation);
    }
    if choice.kind == crate::ObjectGroupChoiceKind::PlayerOrPlaneswalker {
        if graph.decision_control.map(|c| c.authority)
            != engine.decision_authority(choice.decision_player)
            || !graph.valid_damage_recipient(&engine.pack)
            || !selection_group::restore(engine, graph, bindings, choice, subject)?
        {
            return Err(Error::InvalidObservation);
        }
        return Ok(());
    }
    if choice.kind == crate::ObjectGroupChoiceKind::CommanderReturn {
        let prior = restore_prior_groups(graph, bindings, &choice.prior)?;
        return commander_return::restore_redirect(engine, bindings, choice, subject, prior);
    }
    let mandatory_payment = choice.kind == crate::ObjectGroupChoiceKind::CostPayment
        && matches!(
            subject,
            InFlightSubject::ResolutionAbility(object)
                if crate::game::resolution_object_payment::mandatory(engine.rules_query(), object)
        );
    if choice.mandatory_payment != mandatory_payment {
        return Err(Error::InvalidObservation);
    }
    if resource_payment::restore(engine, graph, bindings, choice, subject)? {
        return Ok(());
    }
    let mill_seed = mill_entry_seed(engine, graph, bindings, hypothesis)?;
    let receipt_required = mill_seed.is_some();
    if devour::restore(engine, graph, bindings, choice, subject, mill_seed)? {
        return Ok(());
    }
    if receipt_required {
        return Err(Error::InvalidObservation);
    }
    if crate::game::draw_return_choice::restore(engine, graph, subject)? {
        return if selection_group::restore(engine, graph, bindings, choice, subject)? {
            Ok(())
        } else {
            Err(Error::InvalidObservation)
        };
    }
    if engine.decision_authority(choice.decision_player) != Some(graph.viewer) {
        if crate::game::resolution_evaluation::creature_types::piles::pinned(graph, &engine.pack)
            && players_selection::restore(engine, graph, bindings, choice, subject, hypothesis)?
        {
            return Ok(());
        }
        if (choice.ordered || players_selection::public_graveyard(engine, bindings, choice))
            && players_selection::restore(engine, graph, bindings, choice, subject, hypothesis)?
        {
            return Ok(());
        }
        return if library_top::restore_public_reveal(engine, graph, bindings, choice, subject)? {
            Ok(())
        } else {
            Err(Error::InvalidObservation)
        };
    }
    if players_selection::restore(engine, graph, bindings, choice, subject, hypothesis)? {
        return Ok(());
    }
    if milled_selection::restore(
        engine,
        bindings,
        choice,
        subject,
        hypothesis.milled_selection_receipt.as_ref(),
    )? {
        return Ok(());
    }
    if crafted_group::restore(engine, bindings, snapshots, choice, subject)? {
        return Ok(());
    }
    if selection_group::restore(engine, graph, bindings, choice, subject)? {
        return Ok(());
    }
    if voting_payoff_group::restore(engine, graph, bindings, choice, subject)? {
        return Ok(());
    }
    if library_top::restore(engine, graph, bindings, choice, subject)? {
        return Ok(());
    }
    if coordinated_group::restore(engine, graph, bindings, snapshots, choice, subject)? {
        return Ok(());
    }
    if !choice.completed_sacrifice_slots.is_empty() {
        return Err(Error::InvalidObservation);
    }
    if phase_out::restore(engine, graph, bindings, choice, subject)? {
        return Ok(());
    }
    let inspected = choice
        .inspected
        .iter()
        .map(|card| card.handle)
        .collect::<BTreeSet<_>>();
    let bind = |handle| {
        if !graph_has_visible_row(graph, handle) {
            return Err(Error::InvalidObservation);
        }
        bindings
            .get(&handle)
            .copied()
            .ok_or(Error::InvalidObservation)
    };
    let bind_candidate = |handle| {
        if !graph_has_visible_row(graph, handle) && !inspected.contains(&handle) {
            return Err(Error::InvalidObservation);
        }
        bindings
            .get(&handle)
            .copied()
            .ok_or(Error::InvalidObservation)
    };
    let source = choice.source.map(bind).transpose()?;
    let candidates = choice
        .candidates
        .iter()
        .copied()
        .map(bind_candidate)
        .collect::<Result<Vec<_>, _>>()?;
    let meta = pending_meta(engine, choice.command_player);
    if choice.prior.len() > 64
        || (!choice.prior.is_empty()
            && !matches!(subject, InFlightSubject::ResolutionSpell(object) | InFlightSubject::ResolutionAbility(object)
                if crate::game::multiplayer_group_history::supports(engine, object)))
    {
        return Err(Error::InvalidObservation);
    }
    let spec = crate::ObjectGroupChoiceSpec {
        source,
        kind: choice.kind,
        minimum: choice.minimum,
        maximum: choice.maximum,
        ordered: choice.ordered,
        candidates,
    };
    let mut cursor = InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        choice.decision_player,
        subject,
        spec.clone(),
    )
    .map_err(|_| Error::InvalidObservation)?;
    let direct = matches!(subject, InFlightSubject::ResolutionSpell(spell) | InFlightSubject::ResolutionAbility(spell) if crate::game::multiplayer_group_history::supports(engine, spell));
    if direct {
        engine.in_flight = Some(cursor);
        multiplayer_group::restore_prefix(
            engine,
            graph,
            bindings,
            hypothesis,
            subject.object(),
            multiplayer_group::Prefix {
                groups: &choice.prior,
                placements: &choice.prior_placements,
                target: multiplayer_group::Target::Group(choice.decision_player, &spec),
            },
        )?;
    } else {
        if !hypothesis.concealed_group_answers.is_empty()
            || !hypothesis.concealed_discard_placements.is_empty()
        {
            return Err(Error::InvalidHypothesis);
        }
        cursor.object_group_selections = restore_prior_groups(graph, bindings, &choice.prior)?;
        cursor.batch_optional_payment_answers =
            super::super::batch_optional_payments::bind(graph, bindings)?;
        cursor.refresh_hash();
        engine.in_flight = Some(cursor);
    }
    if !group_inspection_allowed(engine, subject.object(), choice) {
        return Err(Error::InvalidObservation);
    }
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let pending = engine
        .pending_object_group_decision()
        .ok_or(Error::InvalidObservation)?;
    if choice.optional_sacrifice_or_damage
        != (pending.kind == crate::ObjectGroupChoiceKind::SacrificePermanents
            && engine.pending_object_group_can_cancel())
    {
        return Err(Error::InvalidObservation);
    }
    if !direct && !crate::game::collect_evidence_cast::pending(engine) {
        validate_prior_group_players(engine, subject.object(), &choice.prior)?;
    }
    record_pending(engine, meta, MagicOutcome::SuspendedObjectGroup(pending));
    Ok(())
}

fn group_inspection_allowed(
    engine: &MagicEngine,
    subject: ObjectId,
    choice: &SemanticPendingObjectGroup,
) -> bool {
    choice.inspected.is_empty()
        || (choice.kind == crate::ObjectGroupChoiceKind::LibrarySelection
            && (crate::game::target_hand_search::group_choice_pending(engine, subject)
                || crate::game::resolution_object_set_choice::selects_from_library(
                    engine, subject,
                )))
}

fn mill_entry_seed(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    hypothesis: &crate::SemanticRootHypothesis,
) -> Result<Option<crate::state::ProgramEvaluation>, SimulationError> {
    use crate::ObjectGroupChoiceKind;
    let Some(admitted) = hypothesis.library_mill_receipt else {
        return Ok(None);
    };
    let receipt = admitted.receipt();
    let subject = SemanticPendingSubject::ResolutionAbility(receipt.stack_object);
    let pending_entry = graph.pending_object_group.as_ref().is_some_and(|choice| {
        choice.subject == subject
            && matches!(
                choice.kind,
                ObjectGroupChoiceKind::SacrificePermanents | ObjectGroupChoiceKind::RevealHandCards
            )
    }) || graph
        .pending_variables
        .as_ref()
        .is_some_and(|choice| choice.effect_entry && choice.subject == subject)
        || graph
            .pending_entry_values
            .as_ref()
            .is_some_and(|choice| choice.effect_entry && choice.spell == receipt.stack_object)
        || graph.pending_targets.as_ref().is_some_and(|choice| {
            choice.subject == subject && choice.purpose.asks_entry_question()
        });
    let invalid = SimulationError::InvalidObservation;
    if !pending_entry {
        return Err(invalid);
    }
    let stack = *bindings.get(&receipt.stack_object).ok_or(invalid)?;
    let creature = *bindings.get(&receipt.creature).ok_or(invalid)?;
    crate::game::resolution_evaluation::library_mill::restore_entry(
        engine,
        stack,
        receipt.player,
        creature,
        receipt.visits,
        receipt.arrivals,
    )
    .map(Some)
    .map_err(|_| invalid)
}

pub(super) fn restore_prior_groups(
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    prior: &[SemanticPriorObjectGroup],
) -> Result<Vec<ObjectGroupSelection>, SimulationError> {
    let bind = |handle| {
        if !graph_has_visible_row(graph, handle) {
            return Err(SimulationError::InvalidObservation);
        }
        bindings
            .get(&handle)
            .copied()
            .ok_or(SimulationError::InvalidObservation)
    };
    prior
        .iter()
        .map(|prior| {
            let candidates = prior
                .candidates
                .iter()
                .copied()
                .map(bind)
                .collect::<Result<Vec<_>, _>>()?;
            let objects = prior
                .selected
                .iter()
                .copied()
                .map(bind)
                .collect::<Result<Vec<_>, _>>()?;
            let selected = objects.iter().copied().collect::<BTreeSet<_>>();
            if objects.len() < prior.minimum as usize
                || objects.len() > prior.maximum as usize
                || selected.len() != objects.len()
                || objects.iter().any(|object| !candidates.contains(object))
            {
                return Err(SimulationError::InvalidObservation);
            }
            Ok(ObjectGroupSelection {
                choice: crate::ObjectGroupChoiceSpec {
                    source: prior.source.map(bind).transpose()?,
                    kind: prior.kind,
                    minimum: prior.minimum,
                    maximum: prior.maximum,
                    ordered: prior.ordered,
                    candidates,
                },
                objects,
            })
        })
        .collect()
}

pub(super) fn validate_prior_group_players(
    engine: &MagicEngine,
    spell: ObjectId,
    prior: &[SemanticPriorObjectGroup],
) -> Result<(), SimulationError> {
    if prior.is_empty() {
        return Ok(());
    }
    let players = crate::game::resource_equalization::prior_choice_players(engine, spell)
        .ok_or(SimulationError::InvalidObservation)?;
    if !players
        .into_iter()
        .eq(prior.iter().map(|choice| choice.decision_player))
    {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(())
}

fn graph_has_visible_row(graph: &SemanticReferenceGraph, handle: AnalysisHandle) -> bool {
    graph.battlefield.iter().any(|row| row.handle == handle)
        || graph.stack.iter().any(|row| row.object == handle)
        || graph
            .zones
            .iter()
            .any(|zone| zone.cards.iter().any(|row| row.handle == handle))
        || graph.recipient_hand.iter().any(|row| row.handle == handle)
        || graph
            .visible_other_hands
            .iter()
            .any(|row| row.handle == handle)
        || graph.visible_library.iter().any(|row| row.handle == handle)
}

fn restore_tap_state(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingTapState,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
    {
        return Err(Error::InvalidObservation);
    }
    let subject = restore_subject(engine, graph, bindings, choice.subject)?;
    if !matches!(
        subject,
        InFlightSubject::Cast(_)
            | InFlightSubject::CastBack(_)
            | InFlightSubject::ResolutionSpell(_)
            | InFlightSubject::ResolutionAbility(_)
    ) {
        return Err(Error::InvalidObservation);
    }
    let target = *bindings
        .get(&choice.target)
        .ok_or(Error::InvalidObservation)?;
    let meta = pending_meta(engine, choice.command_player);
    let outcome = engine.suspend_resolution_for_tap_state_choice(
        meta,
        subject.object(),
        choice.decision_player,
        target,
    );
    if !matches!(outcome, MagicOutcome::SuspendedTapState(_)) {
        return Err(Error::InvalidObservation);
    }
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    record_pending(engine, meta, outcome);
    Ok(())
}

fn restore_mana_ability_choice(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingManaAbilityChoice,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
    {
        return Err(Error::InvalidObservation);
    }
    let (InFlightSubject::ResolutionSpell(spell) | InFlightSubject::ResolutionAbility(spell)) =
        restore_subject(engine, graph, bindings, choice.subject)?
    else {
        return Err(Error::InvalidObservation);
    };
    let lands = choice
        .lands
        .iter()
        .map(|handle| {
            if !graph.battlefield.iter().any(|row| row.handle == *handle) {
                return Err(Error::InvalidObservation);
            }
            bindings
                .get(handle)
                .copied()
                .ok_or(Error::InvalidObservation)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_spell_resolution_mana_ability_choice(
        &engine.state,
        meta,
        spell,
        choice.decision_player,
        lands,
    )
    .map_err(|_| Error::InvalidObservation)?;
    for selected in &choice.selected_sources {
        if !graph
            .battlefield
            .iter()
            .any(|row| row.handle == selected.source)
        {
            return Err(Error::InvalidObservation);
        }
        cursor
            .record_forced_mana_ability(ManaAbilityActivation {
                source: *bindings
                    .get(&selected.source)
                    .ok_or(Error::InvalidObservation)?,
                ability_ordinal: selected.ability_ordinal,
                mana_kind: selected.mana_kind,
                sacrifice: None,
                counters_removed: selected.counters_removed,
            })
            .map_err(|_| Error::InvalidObservation)?;
    }
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let pending =
        crate::game::forced_mana_transfer::pending(engine).ok_or(Error::InvalidObservation)?;
    if pending.sources.len() != choice.candidates.len()
        || pending
            .sources
            .iter()
            .zip(&choice.candidates)
            .any(|(available, bound)| {
                bindings.get(&bound.source) != Some(&available.source)
                    || available.ability_ordinal != bound.ability_ordinal
                    || available.mana_kind != bound.mana_kind
            })
    {
        return Err(Error::InvalidObservation);
    }
    record_pending(engine, meta, MagicOutcome::SuspendedManaAbility(pending));
    Ok(())
}

fn restore_text_word(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingTextWord,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
    {
        return Err(Error::InvalidObservation);
    }
    let subject = restore_subject(engine, graph, bindings, choice.subject)?;
    if !matches!(
        subject,
        InFlightSubject::Cast(_)
            | InFlightSubject::CastBack(_)
            | InFlightSubject::ResolutionSpell(_)
            | InFlightSubject::ResolutionAbility(_)
    ) {
        return Err(Error::InvalidObservation);
    }
    let target = *bindings
        .get(&choice.target)
        .ok_or(Error::InvalidObservation)?;
    let meta = pending_meta(engine, choice.command_player);
    let outcome = engine.suspend_resolution_for_text_word_choice_subject(
        meta,
        subject,
        choice.decision_player,
        target,
        choice.domain,
    );
    if !matches!(outcome, MagicOutcome::SuspendedTextWord(_)) {
        return Err(Error::InvalidObservation);
    }
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    record_pending(engine, meta, outcome);
    Ok(())
}

fn restore_suspended_mana_ability(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    subject: InFlightSubject,
    player: PlayerId,
    value: Option<&SemanticSuspendedManaAbility>,
) -> Result<Option<Box<SuspendedManaAbility>>, SimulationError> {
    use SimulationError as Error;
    let Some(value) = value else {
        return Ok(None);
    };
    let selected = &value.activation;
    let source = bound_mana_source(engine, bindings, selected.source)?;
    let activation = ManaAbilityActivation {
        source,
        ability_ordinal: selected.ability_ordinal,
        mana_kind: selected.mana_kind,
        sacrifice: None,
        counters_removed: selected.counters_removed,
    };
    let standalone = subject
        == InFlightSubject::ActivatedAbility(AbilityActivation {
            source,
            ability_ordinal: selected.ability_ordinal,
        });
    let during_resolution = value.next_mana_trigger.is_some()
        && matches!(
            subject,
            InFlightSubject::ResolutionSpell(_) | InFlightSubject::ResolutionAbility(_)
        );
    let ability = engine
        .effective_mana_ability_definition(source, selected.ability_ordinal)
        .ok_or(Error::InvalidObservation)?;
    if !(standalone || during_resolution)
        || (engine.rules_query().mana_source_player(source) != Some(player)
            && engine
                .rules_query()
                .other_mana_permission(player, source, ability)
                .is_none())
    {
        return Err(Error::InvalidObservation);
    }
    let needs_activation =
        crate::game::activation::mana_ability_needs_activation(engine.pack.catalog(), ability);
    let kinds = engine
        .effective_mana_ability_kind_choices_for(player, source, selected.ability_ordinal)
        .map_err(Error::RulesFault)?;
    if kinds.is_empty() != selected.mana_kind.is_none()
        || selected.mana_kind.is_some_and(|kind| {
            !engine.mana_pick_offered(player, source, selected.ability_ordinal, &kinds, kind)
        })
        || (needs_activation && value.triggered_mana.is_some())
        || (!needs_activation
            && if standalone {
                !engine.mana_activation_listed(
                    player,
                    &engine.available_priority_mana_abilities(player),
                    activation,
                )
            } else {
                !engine.mana_activation_listed(
                    player,
                    &engine.available_mana_abilities(player),
                    activation,
                )
            })
    {
        return Err(Error::InvalidObservation);
    }
    let triggered_mana = value
        .triggered_mana
        .as_ref()
        .map(|selected| {
            let selected = selected
                .iter()
                .map(|selection| {
                    if engine
                        .card_pack()
                        .catalog()
                        .ability(selection.ability)
                        .is_none()
                    {
                        return Err(Error::InvalidObservation);
                    }
                    Ok(TriggeredManaSelection {
                        source: bound_battlefield(graph, bindings, selection.source)?,
                        ability: selection.ability,
                        amount: selection.amount,
                        produced_kind: selection.produced_kind,
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            if !engine
                .mana_trigger_elections_valid(player, activation, &selected)
                .map_err(|_| Error::InvalidObservation)?
            {
                return Err(Error::InvalidObservation);
            }
            Ok(selected)
        })
        .transpose()?;
    Ok(Some(Box::new(SuspendedManaAbility {
        activation,
        triggered_mana,
        next_mana_trigger: value.next_mana_trigger,
        payment_resume: None,
    })))
}

fn restore_variables(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    snapshots: &BTreeMap<crate::SemanticSnapshotHandle, LastKnownId>,
    players: &[PlayerId],
    variables: &SemanticPendingVariables,
    mill_seed: Option<crate::state::ProgramEvaluation>,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let subject = restore_subject(engine, graph, bindings, variables.subject)?;
    let controlled_cast =
        crate::game::controlled_play::cast_authority(engine, subject, variables.decision_player);
    let authority =
        controlled_cast.or_else(|| engine.decision_authority(variables.decision_player));
    // The pass which starts Rebound can belong to another player. Verify
    // the complete priority window and the live trigger's exact exiled card
    // before allowing its controller to finish the variable announcement.
    let rebound_cast = matches!(
        subject,
        InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
    ) && engine
        .stack_object_after_pass(variables.command_player)
        .and_then(|stack| crate::game::rebound::stack_source(engine, stack))
        == Some((subject.object(), variables.decision_player))
        && engine
            .state
            .active_object(subject.object())
            .is_some_and(|object| {
                object.location == engine.location(crate::state::ZoneKind::Exile, None)
            });
    // A cast-copy trigger, of cipher or paradigm, offers its cast after the
    // same kind of pass. Bind the pass to the exact copy that the live
    // trigger made.
    let copy_cast = matches!(
        subject,
        InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
    ) && engine
        .stack_object_after_pass(variables.command_player)
        .is_some_and(|stack| {
            crate::game::cipher::casting::copy_source(engine, stack) == Some(subject.object())
                && crate::game::cipher::casting::source(engine, stack)
                    == Some((subject.object(), variables.decision_player))
        });
    // A Madness cast can likewise be offered by a trigger resolved by the
    // other player's pass. Bind both the pass and the exact exiled candidate
    // to the same live Madness instruction; card identity alone is not a
    // permission to cast it.
    let madness_cast = matches!(subject, InFlightSubject::Cast(_))
        && engine
            .stack_object_after_pass(variables.command_player)
            .is_some_and(|stack| {
                crate::game::madness::cast_source(
                    engine,
                    subject.object(),
                    variables.decision_player,
                ) == Some(stack)
            });
    let room_cast = matches!(
        subject,
        InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
    ) && crate::game::resolution_evaluation::draw_cast::chooses_face(engine)
        && crate::game::resolution_evaluation::draw_cast::cast_context(
            engine,
            subject.object(),
            variables.decision_player,
        )
        .is_some();
    if !players.contains(&variables.command_player)
        || !players.contains(&variables.decision_player)
        || (authority != Some(graph.viewer) && graph.bidding.is_none())
        || (matches!(
            variables.subject,
            SemanticPendingSubject::Cast(_)
                | SemanticPendingSubject::CastBack(_)
                | SemanticPendingSubject::CastFace { .. }
                | SemanticPendingSubject::ActivatedAbility { .. }
        ) && variables.command_player != variables.decision_player
            && !room_cast
            && !rebound_cast
            && !copy_cast
            && !madness_cast
            && controlled_cast.is_none())
    {
        return Err(Error::InvalidObservation);
    }
    if variables.prior.len() > 1
        || variables.prior.iter().any(|prior| {
            prior.decision_player != variables.decision_player
                || prior.kind != crate::ObjectGroupChoiceKind::CostPayment
                || prior.ordered
        })
    {
        return Err(Error::InvalidObservation);
    }
    let choices =
        reconstruct_pending_announcement(engine, &variables.announcement, bindings, snapshots)?;
    let meta = pending_meta(engine, variables.command_player);
    let mut cursor = InFlightAction::for_subject_variables_with_player(
        &engine.state,
        meta,
        subject,
        variables.decision_player,
        variables.variables.clone(),
        choices,
    )
    .map_err(|_| Error::InvalidObservation)?;
    restore_cast_form(engine, &mut cursor, variables.subject)?;
    cursor.object_group_selections = restore_prior_groups(graph, bindings, &variables.prior)?;
    cursor.mana_ability = restore_suspended_mana_ability(
        engine,
        graph,
        bindings,
        subject,
        variables.command_player,
        variables.mana_ability.as_ref(),
    )?;
    if let Some(progress) = &graph.bidding {
        graph.validate_bidding()?;
        cursor.evaluation = Some(
            crate::game::resolution_evaluation::bidding::rebuild(
                engine,
                subject.object(),
                progress,
            )
            .map_err(|_| Error::InvalidObservation)?,
        );
    }
    if let Some(progress) = &graph.bounded_draw_progress {
        if variables.effect_entry || !variables.prior.is_empty() || variables.mana_ability.is_some()
        {
            return Err(Error::InvalidObservation);
        }
        cursor.evaluation = Some(
            crate::game::resolution_evaluation::bounded_draws::rebuild(
                engine,
                subject.object(),
                progress,
            )
            .map_err(|_| Error::InvalidObservation)?,
        );
    }
    if variables.effect_entry {
        if !variables.prior.is_empty() || variables.mana_ability.is_some() {
            return Err(Error::InvalidObservation);
        }
        cursor.evaluation = Some(
            crate::game::resolution_evaluation::entry_integer::rebuild_public_values_from(
                engine,
                subject,
                &variables.entry_integers,
                &variables
                    .entry_values
                    .iter()
                    .map(|value| {
                        value.map(|value| match value {
                            crate::SemanticEntryValue::Player(p) => {
                                crate::state::TypedValue::Player(p)
                            }
                            crate::SemanticEntryValue::Color(c) => {
                                crate::state::TypedValue::Color(c)
                            }
                            crate::SemanticEntryValue::CreatureType(t) => {
                                crate::state::TypedValue::CreatureType(t)
                            }
                            crate::SemanticEntryValue::CardType(t) => {
                                crate::state::TypedValue::CardType(t)
                            }
                            crate::SemanticEntryValue::CardName(name) => {
                                crate::state::TypedValue::CardName(name)
                            }
                            crate::SemanticEntryValue::BasicLandType(t) => {
                                crate::state::TypedValue::BasicLandType(t)
                            }
                            crate::SemanticEntryValue::Payment(ordinal) => {
                                crate::state::TypedValue::Integer(vizier_core::CheckedI64::new(
                                    i64::from(ordinal),
                                ))
                            }
                        })
                    })
                    .collect::<Vec<_>>(),
                &[],
                &graph.entry_copy_answers(bindings)?,
                mill_seed,
            )
            .map_err(|_| Error::InvalidObservation)?,
        );
    } else if !variables.entry_integers.is_empty() || !variables.entry_values.is_empty() {
        return Err(Error::InvalidObservation);
    }
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    if !variables.prior.is_empty() && !crate::game::entry_exile::is_pending(engine) {
        return Err(Error::InvalidObservation);
    }
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let pending = engine
        .pending_variable_decision()
        .ok_or(Error::InvalidObservation)?;
    record_pending(engine, meta, MagicOutcome::SuspendedVariables(pending));
    Ok(())
}

fn reconstruct_pending_announcement(
    engine: &MagicEngine,
    announcement: &SemanticObjectReferences,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    snapshots: &BTreeMap<crate::SemanticSnapshotHandle, LastKnownId>,
) -> Result<StackChoices, SimulationError> {
    use SimulationError as Error;
    if announcement.source.is_some()
        || announcement.paid_cost.is_some()
        || announcement.activated.is_some()
        || announcement.triggered.is_some()
    {
        return Err(Error::InvalidObservation);
    }
    let reference = |value: &SemanticObjectReference| match value {
        SemanticObjectReference::Present(handle) => bindings
            .get(handle)
            .copied()
            .map(ObjectReference::Live)
            .ok_or(Error::IncompleteKnowledge),
        SemanticObjectReference::Snapshot(handle) => snapshots
            .get(handle)
            .copied()
            .map(ObjectReference::LastKnown)
            .ok_or(Error::IncompleteKnowledge),
    };
    announcement
        .choices
        .as_ref()
        .ok_or(Error::InvalidObservation)?
        .reconstruct(
            announcement,
            |target| {
                Ok(match *target {
                    SemanticReferenceTarget::Player(player) => TargetRef::Player(player),
                    SemanticReferenceTarget::Team(team) => TargetRef::Team(team),
                    SemanticReferenceTarget::DepartedAbility => {
                        TargetRef::Object(crate::state::DEPARTED_ABILITY_TARGET)
                    }
                    SemanticReferenceTarget::Object(value) => {
                        let local = reference(&value)?;
                        let object = match local {
                            ObjectReference::Live(object) => object,
                            ObjectReference::LastKnown(id) => engine
                                .rules_query()
                                .last_known(id)
                                .map(|snapshot| snapshot.object.id)
                                .ok_or(Error::IncompleteKnowledge)?,
                        };
                        TargetRef::Object(object)
                    }
                })
            },
            reference,
        )
}

fn restore_modes(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    snapshots: &BTreeMap<crate::SemanticSnapshotHandle, LastKnownId>,
    players: &[PlayerId],
    modes: &SemanticPendingModes,
) -> Result<(), SimulationError> {
    use crate::game::resolution_evaluation::{draw_cast, exile_play::faces};

    use SimulationError as Error;
    if let Some(pending) = &modes.suspended_payment {
        if graph.pending_payment.is_some()
            || modes.subject != pending.subject
            || modes.command_player != pending.command_player
            || modes.decision_player != pending.decision_player
            || engine.decision_authority(modes.decision_player) != Some(graph.viewer)
            || modes.minimum != 1
            || modes.maximum != 1
            || modes.gift != crate::state::GiftPromise::Unannounced
            || modes.collect_evidence.is_some()
            || modes.offered.is_some()
            || modes.waiver_declined
            || pending.mana_ability.is_some()
        {
            return Err(Error::InvalidObservation);
        }
        payment::restore(engine, graph, bindings, snapshots, players, pending)?;
        let mut cursor = engine.in_flight.take().ok_or(Error::InvalidObservation)?;
        let mut ability = restore_suspended_mana_ability(
            engine,
            graph,
            bindings,
            cursor.subject,
            cursor.decision_player,
            modes.mana_ability.as_ref(),
        )?
        .ok_or(Error::InvalidObservation)?;
        let InFlightStage::Payment(choices) = &cursor.stage else {
            return Err(Error::InvalidObservation);
        };
        ability.payment_resume = Some(Box::new(choices.clone()));
        cursor
            .advance_mana_trigger(*ability, modes.modes.clone())
            .map_err(|_| Error::InvalidObservation)?;
        let meta = cursor.meta;
        engine.in_flight = Some(cursor);
        engine
            .validate_in_flight()
            .map_err(|_| Error::InvalidObservation)?;
        let decision = engine
            .pending_mode_decision()
            .ok_or(Error::InvalidObservation)?;
        record_pending(engine, meta, MagicOutcome::SuspendedModes(decision));
        return Ok(());
    }
    let subject = restore_subject(engine, graph, bindings, modes.subject)?;
    let room_cast = matches!(
        subject,
        InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
    ) && draw_cast::chooses_face(engine)
        && draw_cast::cast_context(engine, subject.object(), modes.decision_player).is_some();
    let controlled_face = crate::game::controlled_play::land::face_context(
        engine,
        subject,
        modes.decision_player,
        &modes.modes,
    );
    let controlled_cast =
        crate::game::controlled_play::cast_authority(engine, subject, modes.decision_player);
    let authority = controlled_face
        .map(|context| context.controller)
        .or(controlled_cast)
        .or_else(|| engine.decision_authority(modes.decision_player));
    let public_face = faces::context(engine, subject, modes.decision_player, &modes.modes)
        .is_some()
        && engine
            .card_definition(subject.object())
            .is_some_and(|card| faces::public_land_forms(&engine.pack, card));
    // An opponent chooses the mode of this spell (rule 700.2e).
    let handed = crate::game::mode_chooser::by_opponent(engine, subject)
        && crate::game::mode_chooser::candidates(engine, modes.command_player)
            .contains(&modes.decision_player);
    if modes.minimum > modes.maximum
        || (!engine.mode_subject_allows_repetition(subject)
            && modes.maximum as usize > modes.modes.len())
        || !players.contains(&modes.command_player)
        || !players.contains(&modes.decision_player)
        || (matches!(
            modes.subject,
            SemanticPendingSubject::Cast(_)
                | SemanticPendingSubject::CastBack(_)
                | SemanticPendingSubject::CastFace { .. }
                | SemanticPendingSubject::ActivatedAbility { .. }
        ) && ((modes.command_player != modes.decision_player
            && !handed
            && !room_cast
            && controlled_face.is_none()
            && controlled_cast.is_none()
            && crate::game::resolution_evaluation::discover_cast_player(engine, subject)
                != Some(modes.decision_player))
            || (!public_face && authority != Some(graph.viewer))))
    {
        return Err(Error::InvalidObservation);
    }
    let object = subject.object();
    if let Some(cursor) = &engine.in_flight
        && ((cursor.subject != subject && !(room_cast && cursor.subject == InFlightSubject::Cast(object)))
            // A fresh root starts resolution with a local system command. The
            // observation retains the player whose priority pass started it.
            || (cursor.meta.player != modes.command_player
                && !(cursor.meta.origin == CommandOrigin::System
                    && matches!(subject, InFlightSubject::ResolutionAbility(_))))
            || cursor.decision_player != modes.decision_player
            || (!room_cast && !matches!(
                &cursor.stage,
                InFlightStage::Modes {
                    minimum,
                    maximum,
                    modes: options,
                    gift,
                } if *minimum == modes.minimum
                    && *maximum == modes.maximum
                    && *options == modes.modes
                    && *gift == modes.gift
            )))
    {
        return Err(Error::InvalidObservation);
    }
    let meta = pending_meta(engine, modes.command_player);
    let mut cursor = InFlightAction::for_subject_modes_with_player(
        &engine.state,
        meta,
        subject,
        modes.decision_player,
        modes.minimum,
        modes.maximum,
        modes.modes.clone(),
    )
    .map_err(|_| Error::InvalidObservation)?;
    if let InFlightStage::Modes { gift, .. } = &mut cursor.stage {
        *gift = modes.gift;
    }
    if handed {
        cursor
            .cast_choices
            .set_mode_chooser(Some(modes.decision_player));
    }
    restore_cast_form(engine, &mut cursor, modes.subject)?;
    cursor.mana_ability = restore_suspended_mana_ability(
        engine,
        graph,
        bindings,
        subject,
        modes.decision_player,
        modes.mana_ability.as_ref(),
    )?;
    if cursor
        .mana_ability
        .as_ref()
        .is_some_and(|mana| mana.next_mana_trigger.is_none())
    {
        return Err(Error::InvalidObservation);
    }
    cursor.cast_choices.offered = modes.offered;
    cursor.cast_choices.waiver_declined = modes.waiver_declined;
    cursor.cast_choices.set_collect_evidence(
        modes
            .collect_evidence
            .as_ref()
            .map(|(minimum, selected)| {
                Ok::<_, Error>((
                    *minimum,
                    selected
                        .iter()
                        .map(|handle| {
                            if !graph_has_visible_row(graph, *handle) {
                                return Err(Error::InvalidObservation);
                            }
                            bindings
                                .get(handle)
                                .copied()
                                .map(ObjectReference::Live)
                                .ok_or(Error::InvalidObservation)
                        })
                        .collect::<Result<_, _>>()?,
                ))
            })
            .transpose()?,
    );
    cursor.refresh_hash();
    let pending = PendingModeDecision {
        allow_repetition: engine.mode_subject_allows_repetition(cursor.subject),
        budget: engine.mode_subject_budget(cursor.subject, &modes.modes),
        id: cursor.decision,
        player: modes.decision_player,
        authority: authority.ok_or(Error::InvalidObservation)?,
        spell: object,
        expected_revision: cursor.decision_revision,
        minimum: modes.minimum,
        maximum: modes.maximum,
        modes: modes.modes.clone(),
    };
    crate::game::resolution_evaluation::retain_discover_cast(engine, &mut cursor);
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    record_pending(engine, meta, MagicOutcome::SuspendedModes(pending));
    Ok(())
}

fn pending_meta(engine: &MagicEngine, command_player: PlayerId) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(u64::from(command_player.0)),
        player: command_player,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    }
}

fn record_pending(engine: &mut MagicEngine, meta: MagicCommandMeta, outcome: MagicOutcome) {
    record_pending_command(engine, meta, MagicCommand::PassPriority, outcome);
}

fn record_pending_command(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
    outcome: MagicOutcome,
) {
    // Production resume checks its local transaction ledger as well as the
    // cursor. This is a fresh root's own command, not a copied authoritative
    // command identity or a claim about its cause.
    engine.idempotency.insert(
        (meta.actor, meta.command_id),
        StoredOutcome {
            meta,
            command,
            resumes: Vec::new(),
            outcome,
        },
    );
}

#[path = "semantic_root_pending_crafted_group.rs"]
mod crafted_group;
