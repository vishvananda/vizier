//! Evaluate between reducer-staged effects and retain the cursor across decisions.

use vizier_core::{ObjectId, PlayerId};

use super::command::{
    BoundaryPlan, BoundaryPreparation, InitialMutation, InitialPlan, ResolutionAnswers,
    ResolutionDecision, faulted, initial_mutations,
};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, CommittedEvent, MagicEventKind, MagicState, ObjectReference, ProgramEvaluation,
    RulesSource, ZoneChangeRequest, ZoneKind,
};

#[path = "resolution_evaluation_exile_play.rs"]
pub(in crate::game) mod exile_play;

#[path = "resolution_evaluation_adamant.rs"]
mod adamant;
#[cfg(test)]
pub(super) use adamant::assert_guarded_scry_uses_the_cursor;
#[path = "resolution_evaluation_admission.rs"]
mod admission;
#[cfg(test)]
pub(super) use admission::hand_discard::tests::revealed_discard_admission_refuses_an_unowned_tail_or_count;
#[cfg(test)]
pub(super) use admission::optional_hand_discard::tests::optional_private_nonland_hand_discard_is_admitted_only_for_its_aura_trigger;
#[path = "resolution_evaluation_attached_choice_prefix.rs"]
mod attached_choice_prefix;
#[path = "resolution_evaluation_attacking_copy.rs"]
pub(in crate::game) mod attacking_copy;
#[path = "resolution_evaluation_basic_land_search.rs"]
mod basic_land_search;
#[path = "resolution_evaluation_choice.rs"]
mod choice;
#[path = "resolution_evaluation_clash.rs"]
pub(in crate::game) mod clash;
#[path = "resolution_evaluation_clash_work.rs"]
pub(in crate::game) mod clash_work;
#[path = "resolution_evaluation_coins.rs"]
mod coins;
#[path = "resolution_evaluation_copy_card.rs"]
pub(in crate::game) mod copy_card;
#[path = "resolution_evaluation_counter_adjustment.rs"]
pub(in crate::game) mod counter_adjustment;
#[path = "resolution_evaluation_counter_choice.rs"]
pub(in crate::game) mod counter_choice;
#[path = "resolution_evaluation_counter_distribution.rs"]
pub(in crate::game) mod counter_distribution;
#[path = "resolution_evaluation_guess.rs"]
pub(in crate::game) mod guess;
#[path = "resolution_evaluation_kept_question.rs"]
mod kept_question;
#[path = "resolution_evaluation_kinship_prefix.rs"]
mod kinship_prefix;
#[path = "resolution_evaluation_object_selection.rs"]
pub(in crate::game) mod object_selection;
#[path = "resolution_evaluation_optional_equipment.rs"]
pub(in crate::game) mod optional_equipment;
#[path = "resolution_evaluation_piles.rs"]
pub(in crate::game) mod piles;
#[path = "resolution_evaluation_players_selection.rs"]
pub(in crate::game) mod players_selection;
#[path = "resolution_evaluation_public_library_piles.rs"]
pub(in crate::game) mod public_library_piles;
#[path = "resolution_evaluation_recruit.rs"]
mod recruit;
#[path = "resolution_evaluation_region_card_move.rs"]
pub(in crate::game) mod region_card_move;
#[path = "resolution_evaluation_requirements.rs"]
mod requirements;
#[path = "resolution_evaluation_retarget.rs"]
pub(in crate::game) mod retarget;
#[path = "resolution_evaluation_selected_exile.rs"]
mod selected_exile;
#[path = "resolution_evaluation_selection_prefix.rs"]
pub(in crate::game) mod selection_prefix;
#[path = "resolution_evaluation_simultaneous_sacrifice.rs"]
pub(in crate::game) mod simultaneous_sacrifice;
#[path = "resolution_evaluation_stack_copy.rs"]
pub(in crate::game) mod stack_copy;
#[path = "resolution_evaluation_voting.rs"]
pub(in crate::game) mod voting;
#[path = "resolution_evaluation_voting_payoff.rs"]
pub(in crate::game) mod voting_payoff;
pub(crate) use admission::{verify_invocations, verify_invocations_from};
pub(in crate::game) use region_card_move::{
    pending as pending_region_card_move, pending_private_hand as pending_private_hand_card_move,
};
#[path = "resolution_evaluation_connive.rs"]
mod connive;
#[path = "resolution_evaluation_connive_prefix.rs"]
mod connive_prefix;
pub(in crate::game) use connive_prefix::{
    looped as looped_connive, rebuild_discard as rebuild_connive_prefix,
    rebuild_subset as rebuild_phase_out_prefix, recover as recover_connive_prefix,
};
#[path = "resolution_evaluation_chosen_movement.rs"]
mod chosen_movement;
#[cfg(test)]
pub(in crate::game) use chosen_movement::tests::exercise_chosen_movement;
#[path = "resolution_evaluation_cipher.rs"]
pub(in crate::game) mod cipher;
#[path = "resolution_evaluation_context.rs"]
mod context;
#[path = "resolution_evaluation_prefix_evidence.rs"]
mod prefix_evidence;
#[cfg(test)]
#[path = "resolution_evaluation_prefix_evidence_tests.rs"]
mod prefix_evidence_tests;
#[path = "resolution_evaluation_prefix.rs"]
mod reconstruction;
#[path = "resolution_evaluation_target_tap_prefix.rs"]
mod target_tap_prefix;
pub(in crate::game) use reconstruction::{
    committed_prefix_operation, read_only_operation, rebuild_scalar_prefix, recover_scalar_prefix,
};
#[path = "resolution_evaluation_time_travel.rs"]
mod time_travel;
pub(super) use context::all_spell_targets_illegal;
pub(super) use context::{
    rebuild_crafted_attack, rebuild_crafted_attack_offer, rebuild_milled_selection,
};
pub(in crate::game) use time_travel::{
    rebuild as rebuild_time_travel_prefix, recover as recover_time_travel_prefix,
};
#[path = "resolution_evaluation_coordinated_land_selection.rs"]
mod coordinated_land_selection;
#[path = "resolution_evaluation_coordinated_prefix.rs"]
mod coordinated_prefix;
#[cfg(test)]
pub(in crate::game) use coordinated_prefix::rebuild as rebuild_coordinated_group_prefix;

#[path = "resolution_evaluation_damage.rs"]
mod damage;
pub(in crate::game) use damage::rebuild_first_spell_request as rebuild_first_spell_damage;
#[path = "resolution_evaluation_departure.rs"]
mod departure;
#[cfg(test)]
#[path = "resolution_evaluation_destroy_surveil_tests.rs"]
mod destroy_surveil_tests;
#[path = "resolution_evaluation_destruction.rs"]
pub(in crate::game) mod destruction;
#[path = "resolution_evaluation_discover.rs"]
mod discover;
#[path = "resolution_evaluation_discover_cast.rs"]
mod discover_cast;
#[path = "resolution_evaluation_distinct_power.rs"]
mod distinct_power;
pub(in crate::game) use discover::{
    evaluation as discover_evaluation, instruction as discover_instruction,
    rebuild_direct as rebuild_discover_direct, resume as resume_discover,
    resume_cast as resume_discover_cast,
};
pub(in crate::game) use discover_cast::{
    attach as retain_discover_cast, player as discover_cast_player, public as public_discover_cast,
};
#[path = "resolution_evaluation_discard.rs"]
mod discard;
#[path = "resolution_evaluation_hand_discard.rs"]
mod hand_discard;
pub(super) use hand_discard::{begin_after_hand_discard, has_hand_discard_tail};
#[path = "resolution_evaluation_cast_payment_prefix.rs"]
mod cast_payment_prefix;
#[path = "resolution_evaluation_discard_followup_prefix.rs"]
mod discard_followup_prefix;
#[path = "resolution_evaluation_discard_prefix.rs"]
mod discard_prefix;
#[path = "resolution_evaluation_teamwork_discard_prefix.rs"]
mod teamwork_discard_prefix;
pub(in crate::game) use discard::valid_spell_placement as valid_discard_spell_placement;
pub(in crate::game) use discard_prefix::rebuild as rebuild_discard_placement_prefix;
pub(in crate::game) use held_discard::same_point as same_held_discard_point;
pub(in crate::game) use request_prefix::{held_discard_revealed, rebuild_revealed_hand_request};
#[path = "resolution_evaluation_modal_prefix.rs"]
mod modal_prefix;
#[path = "resolution_evaluation_ordered_observation.rs"]
pub(in crate::game) mod ordered_observation;
#[path = "resolution_evaluation_reading_loop.rs"]
mod reading_loop;
#[path = "resolution_evaluation_relocation_prefix.rs"]
mod relocation_prefix;
#[path = "resolution_evaluation_request_prefix.rs"]
mod request_prefix;
pub(in crate::game) use proliferate_prefix::rebuild_at_mode as rebuild_proliferate_at_mode;
pub(in crate::game) use request_prefix::rebuild_cloak_subset;
pub(in crate::game) use request_prefix::rebuild_library_choice_at_mode;
#[path = "resolution_evaluation_resource_payment.rs"]
pub(in crate::game) mod resource_payment;
pub(in crate::game) use request_prefix::equivalent as equivalent_region_card_pending;
pub(in crate::game) use request_prefix::{
    public_library_reveal, rebuild_clash as rebuild_clash_prefix,
    rebuild_discard as rebuild_discard_prefix, rebuild_draw as rebuild_draw_prefix,
    rebuild_public_library_piles as rebuild_public_library_piles_prefix,
    rebuild_random_hand_life as rebuild_random_hand_life_prefix,
    rebuild_vote as rebuild_voting_prefix,
};
#[path = "resolution_evaluation_bidding.rs"]
pub(in crate::game) mod bidding;
#[path = "resolution_evaluation_bounded_draws.rs"]
pub(in crate::game) mod bounded_draws;
#[path = "resolution_evaluation_draw.rs"]
mod draw;
#[path = "resolution_evaluation_draw_history.rs"]
mod draw_history;
#[cfg(test)]
pub(in crate::game) use draw_history::tests::entry_draw_is_admitted_to_the_cursor_and_keeps_the_cast_predecessor;
pub(in crate::game) use resource_payment::draw_cast;
#[path = "resolution_evaluation_entry_devour.rs"]
pub(in crate::game) mod devour;
#[path = "resolution_evaluation_entry.rs"]
mod entry;
#[path = "resolution_evaluation_entry_copy.rs"]
pub(in crate::game) mod entry_copy;
#[path = "resolution_evaluation_entry_integer.rs"]
pub(in crate::game) mod entry_integer;
#[path = "resolution_evaluation_entry_recorded.rs"]
mod entry_recorded;
pub(in crate::game) use entry_recorded::{
    commit_asking_entries, hidden_from as entry_question_hidden_from,
    rebuild as rebuild_recorded_entry, recorded_for as recorded_entry_cards,
};
#[path = "resolution_evaluation_sequential_entry.rs"]
pub(in crate::game) mod sequential_entry;
#[cfg(test)]
pub(in crate::game) use entry_integer::tests::{
    effect_entry_pending, frozen_entries_share_the_integer_declaration,
};
pub(in crate::game) use entry_integer::{
    host_pending as entry_host_pending, pending as entry_integer_pending,
    resume as resume_entry_integer, resume_defender_selection as resume_entry_defender_selection,
    variable as entry_integer_variable,
};
#[path = "resolution_evaluation_explore.rs"]
mod explore;
#[path = "resolution_evaluation_library_top.rs"]
mod library_top;
#[path = "resolution_evaluation_modal.rs"]
pub(in crate::game) mod modal;
#[path = "resolution_evaluation_modal_counter_payment.rs"]
pub(in crate::game) mod modal_counter_payment;
#[path = "resolution_evaluation_outside_card.rs"]
pub(in crate::game) mod outside_card;
#[path = "resolution_evaluation_settled.rs"]
pub(in crate::game) mod settled;
#[path = "resolution_evaluation_splice.rs"]
mod splice;
pub(in crate::game) use modal::{all_modal_targets_illegal, mode_choices};
#[path = "resolution_evaluation_called_coins.rs"]
pub(in crate::game) mod called_coins;
#[path = "resolution_evaluation_die.rs"]
pub(in crate::game) mod die;
#[path = "resolution_evaluation_planar.rs"]
mod planar;
pub(in crate::game) use die::extra_dice;
#[path = "resolution_evaluation_library_mill.rs"]
pub(in crate::game) mod library_mill;
#[path = "resolution_evaluation_object_coins.rs"]
pub(in crate::game) mod object_coins;
#[path = "resolution_evaluation_object_group.rs"]
mod object_group;
#[path = "resolution_evaluation_proliferate_prefix.rs"]
mod proliferate_prefix;
pub(in crate::game) use proliferate_prefix::{
    rebuild as rebuild_proliferate_prefix, rebuild_populate as rebuild_populate_prefix,
    rebuild_venture as rebuild_venture_prefix,
};
#[path = "resolution_evaluation_blight_prefix.rs"]
mod blight_prefix;
#[path = "resolution_evaluation_phase_out.rs"]
mod phase_out;
pub(in crate::game) use blight_prefix::rebuild as rebuild_blight_prefix;
#[path = "resolution_evaluation_blight.rs"]
mod blight;
#[path = "resolution_evaluation_cloak_subset.rs"]
pub(in crate::game) mod cloak_subset;
#[path = "resolution_evaluation_populate.rs"]
mod populate;
#[path = "resolution_evaluation_proliferate.rs"]
mod proliferate;
#[path = "resolution_evaluation_random_hand_life.rs"]
mod random_hand_life;
#[path = "resolution_evaluation_request.rs"]
mod request;
#[path = "resolution_evaluation_scry.rs"]
mod scry;
#[path = "resolution_evaluation_shuffle_hands.rs"]
mod shuffle_hands;
#[path = "resolution_evaluation_source_choice.rs"]
mod source_choice;
#[path = "resolution_evaluation_top_destination.rs"]
mod top_destination;
#[cfg(test)]
pub(super) use top_destination::tests::return_precedes_surveil_and_subset_choices_resume_without_repeating_it;

pub(in crate::game) use resource_payment::venture;
#[cfg(test)]
pub(super) use source_choice::source_choices_include_referred_departed_incarnations_without_unrelated_history;
pub(in crate::game) use venture::resume as resume_venture;
#[path = "resolution_evaluation_commander.rs"]
pub(in crate::game) mod commander;
#[path = "resolution_evaluation_creature_types.rs"]
pub(in crate::game) mod creature_types;
#[path = "resolution_evaluation_staged_prefix.rs"]
mod staged_prefix;
pub(in crate::game) use staged_prefix::{
    ResolutionRecord, progress as resolution_progress, rebuild_value as rebuild_staged_value,
    same_pending,
};
#[path = "resolution_evaluation_mana_payment.rs"]
pub(in crate::game) mod mana_payment;
#[path = "resolution_evaluation_value_choice.rs"]
mod value_choice;
pub(in crate::game) use request_prefix::rebuild_mana_payment as rebuild_mana_payment_prefix;
#[path = "resolution_evaluation_work.rs"]
mod work;
#[path = "resolution_evaluation_zone_groups.rs"]
mod zone_groups;

#[cfg(test)]
#[path = "resolution_tap_state_draw_tests.rs"]
mod tap_state_draw_tests;

#[cfg(test)]
#[path = "resolution_evaluation_catalog_tests.rs"]
mod catalog_tests;
#[cfg(test)]
#[path = "resolution_evaluation_destroy_rider_tests.rs"]
mod destroy_rider_tests;
#[cfg(test)]
#[path = "resolution_evaluation_scry_entry_tests.rs"]
mod scry_entry_tests;
#[cfg(test)]
#[path = "resolution_evaluation_surveil_composed_tests.rs"]
pub(super) mod surveil_composed_tests;

pub(in crate::game) use basic_land_search::current_choice as basic_land_search_choice;
pub(super) use basic_land_search::pending as pending_basic_land_search;
#[cfg(test)]
pub(super) fn populate_requests_for_test(
    effects: &[crate::game::evaluator::ProgramEffect],
) -> Option<std::collections::VecDeque<crate::state::EvaluationRequest>> {
    request::evaluated_requests(effects, vizier_core::PlayerId(2))
}

pub(super) use blight::{current_candidates as blight_candidates, resume as resume_blight};
pub(super) use choice::pending_outcome;
pub(in crate::game) use coordinated_land_selection::receipts::public as public_coordinated_tap_receipt;
pub(super) use coordinated_land_selection::validate_choice as validate_coordinated_land_selection;
pub(super) use damage::resume as resume_damage;
pub(super) use departure::concede;
pub(in crate::game) use discard::visible_hand_objects as evaluated_hand_inspection;
pub(super) use discard::{
    current_candidates as discard_candidates, resume as resume_discard, resume_placement,
};
pub(super) use draw::{rebuild_remaining_draws, replacement_effect, resume as resume_draw};
pub(super) use entry::{
    begin, begin_after_object_choice, begin_after_payment, begin_after_spell_mode,
    begin_after_spell_object, begin_spell, clear_completed_cursor, is_resolving,
};
pub(super) use explore::{current_choice as explore_choice, pending as pending_explore};
pub(super) use library_top::{
    current_choice as library_top_choice, pending as pending_library_top,
};
pub(in crate::game) use object_group::rebuild as rebuild_object_group_prefix;
pub(in crate::game) use object_group::sorts_candidate_handles;
pub(super) use object_group::{pending as pending_object_group, resume as resume_object_group};
pub(super) use phase_out::stage_matches as phase_out_stage_matches;
pub(super) use populate::{current_candidates as populate_candidates, resume as resume_populate};
pub(super) use proliferate::resume as resume_proliferate;
pub(super) use random_hand_life::{
    current_candidates as random_hand_life_candidates, resume as resume_random_hand_life,
};
pub(super) use scry::current_choice as scry_choice;
pub(super) use scry::pending as pending_scry;
pub(super) use scry::valid_cursor as valid_library_subset_cursor;
pub(in crate::game) use scry::visible_library_objects as evaluated_library_inspection;
pub(in crate::game) use shuffle_hands::rebuild_miracle as rebuild_hand_shuffle_miracle;
pub(in crate::game) use source_choice::source_reference;
pub(super) use source_choice::{
    current_candidates as source_candidates, prompt as source_choice_prompt,
    resume as resume_source,
};
pub(super) use value_choice::resume as resume_value;

/// Whether the pending value choice names a number that the chooser pays.
pub(super) fn chooses_amount(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .and_then(|evaluation| evaluation.requests.front())
        .is_some_and(|request| {
            matches!(request, crate::state::EvaluationRequest::CounterChoice(_))
                || matches!(
                    request,
                    crate::state::EvaluationRequest::ValueChoice(request)
                        if matches!(
                            request.domain,
                            vizier_rules::ScalarChoiceKind::EnergyAmount
                                | vizier_rules::ScalarChoiceKind::LifeAmount
                                | vizier_rules::ScalarChoiceKind::NumberRange { .. }
                                | vizier_rules::ScalarChoiceKind::NumberPair { .. }
                        )
                )
        })
}
pub(super) use work::{resume as resume_work, validate as validate_work};

pub(in crate::game) use entry_integer::{
    admit_unasked as admit_unasked_entries, finish_values as finish_entry_values,
    prepared_value_stage as prepared_entry_value_stage, public_history as public_entry_history,
    reread as reread_entry_evaluation, reserved as entry_reserved,
    value_declarations as entry_value_declarations,
};

pub(in crate::game) fn initial_evaluation(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<ProgramEvaluation, EngineFault> {
    context::Context::load(engine.rules_query(), object)?.new_evaluation(engine.rules_query())
}

pub(super) fn is_blessing_branch(program: &vizier_rules::Program) -> bool {
    matches!(
        program.operations.first(),
        Some(vizier_rules::Operation::Query {
            kind: vizier_rules::QueryKind::PlayerHasCitysBlessing,
            ..
        })
    )
}

/// Whether the program reads what an earlier instruction of it commits: the
/// cards of a conjure, an intensity that it can raise, or the turn's moves.
pub(super) fn reads_committed(program: &vizier_rules::Program) -> bool {
    requirements::counts_moves_after_effect(program)
        || vizier_content_magic::any_operation(&program.operations, &|operation| {
            matches!(
                operation,
                vizier_rules::Operation::Query {
                    kind: vizier_rules::QueryKind::ConjuredSince
                        | vizier_rules::QueryKind::IntensityAdded,
                    ..
                }
            )
        })
}

/// Whether an operation in any block publishes a result that exists only
/// after the cursor commits its event.
fn reads_committed_results(operations: &[vizier_rules::Operation]) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::Select {
                selector: vizier_rules::SelectorKind::ObjectsDealtDamage,
                ..
            } | vizier_rules::Operation::ProposeEventWithResult {
                kind: vizier_rules::ProposalKind::ZoneMove
                    | vizier_rules::ProposalKind::CounterChange
                    | vizier_rules::ProposalKind::DestroyObjects
                    | vizier_rules::ProposalKind::CreateToken
                    | vizier_rules::ProposalKind::CreateTokenCopy,
                ..
            }
        ) || vizier_rules::register_flow::blocks(operation)
            .into_iter()
            .any(reads_committed_results)
    })
}

/// An object is destroyed or sacrificed, and a later instruction reads the
/// counters that an earlier one placed.
fn reads_counters_after_destruction(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{ActionKind, Capability};
    [ActionKind::DestroyObject, ActionKind::SacrificeObject]
        .into_iter()
        .any(|kind| {
            program
                .required_capabilities
                .contains(&Capability::CoreAction(kind))
        })
        && program.operations.windows(2).any(|adjacent| {
            matches!(
                adjacent,
                [
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::CounterChange,
                        ..
                    },
                    vizier_rules::Operation::Query {
                        kind: vizier_rules::QueryKind::ObjectCounterCount,
                        ..
                    },
                ]
            )
        })
}

fn copy_needs_targets(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{ActionKind, Capability};
    // Only the effect path asks for the new targets of a copy of another
    // object that is the one effect of its program.
    [
        ActionKind::CopyStackObject,
        ActionKind::CopyStackObjectForEach,
        ActionKind::DemonstrateCopy,
    ]
    .into_iter()
    .any(|kind| {
        program
            .required_capabilities
            .contains(&Capability::CoreAction(kind))
    })
}

pub(super) fn handles(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{ActionKind, Capability};
    // A copy beside other effects is one instruction of the sequence.
    if stack_copy::sequenced(program) || retarget::sequenced(program) {
        return true;
    }
    if copy_needs_targets(program) {
        return false;
    }
    if is_blessing_branch(program)
        // Only the cursor asks for the new targets of a spell's own copy.
        || program
            .required_capabilities
            .contains(&Capability::CoreAction(ActionKind::CopyResolvingSpell))
        // Each pass of a repeated process reads what the last one left.
        || program
            .required_capabilities
            .contains(&Capability::CoreAction(ActionKind::RepeatProcess))
        || program
            .required_capabilities
            .contains(&Capability::CoreAction(ActionKind::RepeatProcessCapped))
        || staged_prefix::rebuilds(program)
        // A look after an effect reads what the effect left.
        || vizier_rules::choice_prefix::walk_after_shuffle(program)
        || vizier_rules::choice_prefix::looks_after_change(program)
        || vizier_rules::choice_prefix::reads_library_after_change(program)
        // A test of an object reads what the earlier instructions left.
        || vizier_rules::choice_prefix::tests_after_effect(program)
        // The card of a linked exile is read after the exile.
        || vizier_rules::choice_prefix::reads_after_linked_exile(program)
        // A win is tested against what the earlier instructions left.
        || requirements::wins_after_effect(program)
        // A batch of several players commits before a later instruction.
        || vizier_rules::choice_prefix::batch_among_effects(program)
        || vizier_rules::choice_prefix::result_move_in_branch(program)
        // Only the cursor freezes an entry that asks what it attacks.
        || requirements::asks_attacked(program)
        || requirements::hand_batch(program) == requirements::HandBatch::NeedsCursor
        // A later selection reads the result of a damage proposal.
        || (program
            .required_capabilities
            .contains(&Capability::CandidateSelection)
            && program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ProposeEventWithResult {
                        kind: vizier_rules::ProposalKind::Damage,
                        ..
                    }
                )
            }))
        // Damage that follows reads the effect, so it commits first.
        || [
            ActionKind::ForbidDamagePreventionThisTurn,
            ActionKind::ForbidOwnDamagePrevention,
        ]
        .into_iter()
        .any(|action| {
            [Capability::CoreAction(action), Capability::DamageProposal]
                .iter()
                .all(|capability| program.required_capabilities.contains(capability))
        })
        || requirements::untargeted_chosen_discard(program)
        || reads_committed(program)
    {
        return true;
    }
    if let Some(exile_play) = vizier_rules::top_exile_play(program) {
        return matches!(
            exile_play,
            vizier_rules::TopExilePlay::DuringResolution { .. }
        );
    }
    if vizier_content_magic::delayed_aura_return::is_primary(program)
        || shuffle_hands::owns(program)
        || vizier_content_magic::library_mill_walk::matches_program(program)
        || vizier_rules::milled_creature_action::decode(program).is_some()
    {
        return true;
    }
    if reads_committed_results(&program.operations) {
        return true;
    }
    // Pure draw/life sequences preserve printed order through the cursor.
    // Programs with additional capabilities retain their specialized owners.
    if (program
        .required_capabilities
        .iter()
        .filter(|capability| !vizier_rules::is_resolving_spell_exit_capability(capability))
        .count()
        == 2
        && program
            .required_capabilities
            .contains(&Capability::DrawProposal)
        && program
            .required_capabilities
            .contains(&Capability::LifeChangeProposal))
        || requirements::has_ordered_player_proposals(program)
    {
        return true;
    }
    if vizier_content_magic::attached_destroy_damage_program::decode(program, false).is_some()
        || vizier_content_magic::paid_creature_damage_draw::decode(program).is_some()
    {
        return true;
    }
    if ordered_object_effects(program)
        || requirements::draw_and_library_movement(program)
        || requirements::reads_library_top_after_draw(program)
        || requirements::reads_graveyard_after_move(program)
        || requirements::selects_after_token_creation(program)
        || requirements::selects_after_counter_change(program)
        || requirements::reads_after_move(program)
        || requirements::measures_after_effect(program)
        || requirements::counts_after_guarded_placement(program)
        || zone_groups::requires_staging(program)
    {
        return true;
    }
    if draw_history::requires_staging(program) {
        return true;
    }
    // Draw conditions and fights read power after the preceding
    // counter placement, including any replacements (608.2c, 701.14a).
    let capabilities = &program.required_capabilities;
    if capabilities.contains(&Capability::CounterChangeProposal)
        && (capabilities.contains(&Capability::DrawProposal)
            || capabilities.contains(&Capability::CoreAction(ActionKind::Fight)))
    {
        return true;
    }
    if vizier_content_magic::inspected_top_reorder::decode(program).is_some()
        || vizier_content_magic::inspected_library_hand::decode(program).is_some()
    {
        return false;
    }
    if vizier_content_magic::source_count_condition::decode_source_count_branch(program).is_some() {
        return true;
    }
    if program
        .required_capabilities
        .contains(&Capability::CoreAction(
            ActionKind::RevealHandDiscardByChooser,
        ))
    {
        return false;
    }
    if program
        .captures
        .iter()
        .any(|capture| capture.tag == vizier_rules::DAMAGE_SOURCE_CAPTURE)
    {
        return true;
    }
    // A number of an object includes the counters and the continuous effects
    // that the earlier instructions gave it.
    // A fact of a player includes what the earlier instructions did.
    if supports_actions(program)
        && (vizier_rules::choice_prefix::reads_number_after_change(program)
            || vizier_rules::choice_prefix::reads_fact_after_change(program)
            || vizier_rules::choice_prefix::selects_after_continuous_effect(program)
            || vizier_rules::choice_prefix::reads_set_after_other_change(program)
            || vizier_rules::choice_prefix::reads_count_after_change(program)
            || vizier_rules::choice_prefix::reads_successor_after_counter(program))
    {
        return true;
    }
    // A resource quantity may read the power changed by a preceding counter proposal.
    if program
        .required_capabilities
        .contains(&Capability::CounterChangeProposal)
        && program
            .required_capabilities
            .contains(&Capability::CoreAction(ActionKind::AddResource))
    {
        return true;
    }
    // A random discard chooses from the hand that the earlier draws and
    // moves leave.
    if vizier_rules::choice_prefix::random_discard_follows_change(program) {
        return true;
    }
    // A die or coin result exists only after it is committed. A planar action
    // can roll the planar die.
    if [
        ActionKind::PlanarAction,
        ActionKind::RollDie,
        ActionKind::RollKeepHighest,
        ActionKind::RollDice,
        ActionKind::FlipCoins,
        ActionKind::FlipCalledCoins,
        ActionKind::FlipUntilLoss,
    ]
    .into_iter()
    .any(|kind| {
        program
            .required_capabilities
            .contains(&Capability::CoreAction(kind))
    }) {
        return true;
    }
    if adamant::handles(program)
        || distinct_power::requires_staging(program)
        || entry_integer::handles(program)
    {
        return true;
    }
    if matches!(
        program.operations.first(),
        Some(vizier_rules::Operation::Query {
            kind: vizier_rules::QueryKind::GiftWasPromised,
            ..
        })
    ) {
        return true;
    }
    // A preceding counter or destruction changes the environment in which
    // the draw's replacements apply. Stage it through the instruction cursor
    // before asking for the draw, rather than planning the whole spell at once.
    if program
        .required_capabilities
        .contains(&Capability::DrawProposal)
        && [
            ActionKind::DestroyObject,
            ActionKind::DestroyObjects,
            ActionKind::CounterStackObject,
            ActionKind::CounterStackObjectTo,
            ActionKind::SweepStackObjects,
        ]
        .into_iter()
        .any(|kind| {
            program
                .required_capabilities
                .contains(&Capability::CoreAction(kind))
        })
    {
        return true;
    }
    if vizier_content_magic::sequence_staging::reorder_follows_effects(program) {
        return true;
    }
    if vizier_content_magic::attached_counter_threshold::decode(program).is_some()
        || vizier_content_magic::ordered_counter_doubling::decode(program).is_some()
    {
        return true;
    }
    if reads_counters_after_destruction(program) {
        return true;
    }
    if value_choice::program_chooses(&program.operations) {
        return true;
    }
    program.required_capabilities.iter().any(|capability| {
        matches!(capability, Capability::CoreAction(kind) if requirements::uses_evaluator(*kind))
    }) || requirements::has_coordinated_sequence(program)
        || requirements::reads_performed_counts(program)
        || vizier_content_magic::cloak_program::decode(program).is_some_and(|instruction|instruction.procedure==vizier_rules::CloakProcedure::DisguiseSubset)
}

// Each mutation can change what a later effect sees, including which
// replacements apply and whether the original recipient still exists.
fn ordered_object_effects(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{ActionKind, Capability, Operation, ProposalKind, SelectorKind};
    let bounded_targets = matches!(
        program.operations.first(),
        Some(Operation::Select {
            selector: SelectorKind::LegalTargets,
            ..
        })
    );
    // A set tapped by one instruction may be selected again in the
    // next instruction. Its new tap state must be committed before that
    // selection, even when both effects cover different sets (608.2c).
    let taps_set = program
        .required_capabilities
        .contains(&Capability::CoreAction(ActionKind::SetObjectTapped));
    program.required_capabilities.iter().all(|capability| {
        matches!(
            capability,
            Capability::TargetValidation
                | Capability::CounterChangeProposal
                | Capability::CoreAction(ActionKind::DestroyObject | ActionKind::SetObjectTapped)
        ) || vizier_rules::is_resolving_spell_exit_capability(capability)
            || (taps_set
                && matches!(
                    capability,
                    Capability::CandidateSelection
                        | Capability::RegionQuery
                        | Capability::StateQuery
                        | Capability::TapStateProposal
                ))
            || (bounded_targets
                && matches!(
                    capability,
                    Capability::CandidateSelection
                        | Capability::DrawProposal
                        | Capability::LifeChangeProposal
                        | Capability::CoreAction(ActionKind::DestroyObjects)
                ))
    }) && program
        .operations
        .iter()
        .filter(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange | ProposalKind::TapState,
                    ..
                } | Operation::ApplyAction {
                    kind: ActionKind::DestroyObject | ActionKind::SetObjectTapped,
                    ..
                }
            ) || (bounded_targets
                && matches!(
                    operation,
                    Operation::ProposeEvent {
                        kind: ProposalKind::Draw | ProposalKind::LifeChange,
                        ..
                    } | Operation::Simultaneous { .. }
                        | Operation::ApplyAction {
                            kind: ActionKind::DestroyObjects,
                            ..
                        }
                ))
        })
        .nth(usize::from(!bounded_targets))
        .is_some()
}

/// A stack ability also stages the draws that follow its library shuffles.
pub(super) fn handles_ability(program: &vizier_rules::Program) -> bool {
    handles(program)
        || requirements::hand_batch(program) == requirements::HandBatch::DrawsAfterShuffle
}

pub(super) fn supports_invocation(
    definition: &vizier_content_magic::AbilityDefinition,
    program: &vizier_rules::Program,
) -> bool {
    use vizier_rules::ActionKind;
    (handles(program) || requirements::admits_draw(program) || destruction_program(program))
        && definition.resolution_sacrifice.is_none()
        && (definition.resolution_object_choice.is_none()
            || crate::game::program_action::contains(&program.operations, ActionKind::MeldObjects)
            || chosen_movement::supports(definition, program)
            // The Army of an amass is chosen before the cursor starts and
            // stays in the choices of the stack object (rule 701.47a).
            || crate::game::program_action::contains(&program.operations, ActionKind::Amass))
        && definition.resolution_number_choice.is_none()
        && definition.resolution_subgame.is_none()
        && definition
            .resolution_payment
            .as_ref()
            .is_none_or(|payment| {
                payment.preparation_program.is_none() && payment.alternate_program.is_none()
            })
        && supports_actions(program)
}

/// Whether the instruction cursor runs this program after a decision that the
/// engine asked before it: a payment, a sacrifice, or an object or number
/// choice. The decision commits first and its result stays in the choices of
/// the stack ability, from which every later wait rebuilds. Only the question
/// of an attacking entry is admitted here. The work is linear in the program.
pub(super) fn asks_after_decision(
    definition: &vizier_content_magic::AbilityDefinition,
    id: vizier_content_magic::ProgramId,
    program: &vizier_rules::Program,
) -> bool {
    requirements::asks_attacked(program)
        && definition.kind != vizier_content_magic::AbilityKind::Spell
        && definition.programs.resolution == Some(id)
        && definition.resolution_subgame.is_none()
        // A payment repeated for each life lost keeps the resolution open.
        && (definition.resolution_payment.is_none()
            || definition.trigger.as_ref().is_none_or(|trigger| {
                !trigger
                    .captures
                    .contains(&vizier_content_magic::TriggerCapture::LifeLost)
            }))
        // A decision can move the objects that such a parameter would name.
        && (definition.resolution_sacrifice.is_none() && definition.resolution_payment.is_none()
            || program
                .parameters
                .iter()
                .all(|parameter| parameter.value_type != vizier_rules::ValueType::ObjectSet))
        && supports_actions(program)
}

fn destruction_program(program: &vizier_rules::Program) -> bool {
    [
        vizier_rules::ActionKind::DestroyObject,
        vizier_rules::ActionKind::DestroyObjects,
    ]
    .iter()
    .any(|kind| {
        program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(*kind))
    })
}

fn supports_actions(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{ActionKind, Capability};
    (!program
        .required_capabilities
        .contains(&Capability::CoreAction(
            ActionKind::OfferCraftedCreatureAttacking,
        ))
        || vizier_content_magic::crafted_attacker_program::matches(program))
        && (!program
            .required_capabilities
            .contains(&Capability::CoreAction(
                ActionKind::MillAllThenReturnEvenCreature,
            ))
            || vizier_rules::milled_creature_action::decode(program).is_some())
        && (!program
            .required_capabilities
            .contains(&Capability::CoreAction(ActionKind::PublicLibraryPileChoice))
            || vizier_content_magic::public_library_piles::decode(program).is_some())
        && (!program
            .required_capabilities
            .contains(&Capability::CoreAction(ActionKind::MillUntilAndReanimate))
            || vizier_content_magic::library_mill_walk::matches_program(program))
        && (!program
            .required_capabilities
            .contains(&Capability::CoreAction(ActionKind::BoundedPlayerDraws))
            || vizier_content_magic::bounded_player_draws::decode(program).is_some())
        && vizier_content_magic::decode_object_stored_integer(program)
            .is_ok_and(|value| value.is_none())
        && vizier_rules::choice_prefix::ACTIONS_WITHOUT_CURSOR
            .into_iter()
            .all(|kind| {
                !program
                    .required_capabilities
                    .contains(&Capability::CoreAction(kind))
            })
}

/// Optional color selection pauses before the trigger program is evaluated;
/// accepting resumes its ordinary typed color choice and continuous effect.
pub(super) fn supports_optional_color_invocation(
    definition: &vizier_content_magic::AbilityDefinition,
    program: &vizier_rules::Program,
) -> bool {
    if definition.resolution_sacrifice.is_some()
        || definition.resolution_object_choice.is_some()
        || definition.resolution_number_choice.is_some()
        || definition.resolution_subgame.is_some()
        || definition.resolution_payment.is_some()
    {
        return false;
    }
    program.kind == vizier_rules::ProgramKind::TriggerResolution
        && program.operations.iter().any(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::Choose {
                    kind: vizier_rules::DecisionKind::Color,
                    maximum: 1,
                    ..
                }
            )
        })
        && program.operations.iter().any(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreateContinuousEffect,
                    ..
                }
            )
        })
        && program.operations.iter().any(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::RecordChosenValue,
                    ..
                }
            )
        })
}

/// Wait for the next entry question of a suspended entry.
/// The entry question that the cursor holds, as the outcome of its command.
pub(in crate::game) fn entry_choice_pending(engine: &MagicEngine) -> Option<MagicOutcome> {
    engine
        .in_flight
        .as_ref()
        .map(|cursor| choice::pending_outcome(engine, cursor))
}

pub(in crate::game) fn continue_entry_choice(
    engine: &mut MagicEngine,
    player: PlayerId,
    stage: InFlightStage,
    evaluation: ProgramEvaluation,
) -> MagicOutcome {
    choice::continue_choice(engine, player, stage, evaluation, true)
}

pub(super) fn validate(engine: &MagicEngine, cursor: &InFlightAction) -> Result<(), EngineFault> {
    if matches!(cursor.subject, InFlightSubject::ReturnEntry(_)) {
        return crate::game::linked_exile::entry::validate(engine, cursor);
    }
    if cursor
        .subject
        .object_opt()
        .is_some_and(|object| cipher::pending(engine, object))
    {
        return cipher::validate(engine, cursor);
    }
    if devour::pending(engine) {
        return devour::validate(engine, cursor);
    }
    let Some(evaluation) = &cursor.evaluation else {
        if let InFlightSubject::ResolutionAbility(object) = cursor.subject
            && engine.rules_query().is_resolving_object(object)
            && crate::game::resolution_object_choice::current_object_choice(engine, object)
                .is_none()
            && !super::target_hand_search::valid_direct_cursor(engine, cursor)
            && context::Context::load(engine.rules_query(), object)
                .ok()
                .filter(|context| !context.asks_sacrifice(engine))
                .and_then(|context| engine.pack.verified_program(context.program()))
                .is_some_and(|(program, _)| handles(program))
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        return Ok(());
    };
    if !evaluation.entry_copy_answers.is_empty()
        && !matches!(
            evaluation.requests.front(),
            Some(
                crate::state::EvaluationRequest::EntryInteger(_)
                    | crate::state::EvaluationRequest::EntryDevour(_)
            )
        )
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let object = match cursor.subject {
        InFlightSubject::ResolutionAbility(object) => object,
        InFlightSubject::ResolutionSpell(object) => {
            let request = evaluation.requests.front();
            let supported = matches!(
                request,
                Some(crate::state::EvaluationRequest::EntryInteger(_))
            ) || (matches!(cursor.stage, InFlightStage::ObjectChoice { .. })
                && matches!(request, Some(crate::state::EvaluationRequest::Discard(request))
                        if request.revealed_spell_types.is_some())
                && discard::valid_revealed_spell_choice(engine, object, cursor))
                || (matches!(cursor.stage, InFlightStage::DiscardPlacementChoice { .. })
                    && request.is_none()
                    && discard::valid_spell_placement_cursor(engine, object, cursor))
                // A replacement of the token that the spell creates asks
                // before the resolution ends.
                || token_order::active(cursor);
            if !supported {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            object
        }
        InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
            if matches!(
                evaluation.requests.front(),
                Some(crate::state::EvaluationRequest::Discover(_))
            ) || draw_cast::instruction(engine).is_some() =>
        {
            engine
                .active_flow()
                .stack
                .live_resolving()
                .ok_or(EngineFault::InvalidInFlightCursor)?
        }
        InFlightSubject::PlayLand(card) => exile_play::land_entry_parent(engine, cursor, card)
            .ok_or(EngineFault::InvalidInFlightCursor)?,
        _ => return Err(EngineFault::InvalidInFlightCursor),
    };
    if crate::game::tribute::applicable(engine, object)
        && let Some(crate::state::EvaluationRequest::EntryInteger(request)) =
            evaluation.requests.front()
        && crate::game::tribute::is_spell_request(engine, object, request)
    {
        return entry_integer::validate(engine, cursor, request);
    }
    if let Some(crate::state::EvaluationRequest::EntryInteger(request)) =
        evaluation.requests.front()
        && crate::game::each_player_put_permanent::staged_request(engine, object)?.is_some()
    {
        return entry_integer::validate(engine, cursor, request);
    }
    let context = context::Context::load(engine.rules_query(), object)?;
    if !modal::valid(engine.rules_query(), &context, evaluation)
        || !engine.rules_query().is_resolving_object(object)
        || evaluation.continuation.failed
        || (evaluation.continuation.cursor.complete
            && !matches!(evaluation.requests.front(), Some(crate::state::EvaluationRequest::EntryInteger(request)) if request.complete || request.recorded.is_some())
            && !(matches!(cursor.stage, InFlightStage::DiscardPlacementChoice { .. })
                && shuffle_hands::discard_bonus(engine, evaluation).is_some()))
        || !engine
            .rules_query()
            .evaluation_references_are_valid(&evaluation.continuation)
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    request::validate(engine, evaluation)?;
    if token_order::active(cursor) {
        return token_order::validate(engine, cursor, evaluation);
    }
    if ordered_observation::pending(engine, evaluation) {
        let rebuilt = ordered_observation::rebuild(
            engine,
            object,
            cursor.decision_player,
            evaluation.mode_ordinal,
        )?;
        if !cursor.object_group_selections.is_empty()
            || !ordered_observation::equivalent(engine, evaluation, &rebuilt)
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
    }
    shuffle_hands::validate(engine, object, evaluation)?;
    bounded_draws::validate(engine, cursor, evaluation)?;
    if evaluation.completed_vote.is_some() {
        voting_payoff::recover(engine, object, evaluation)?;
    }
    match evaluation.requests.front() {
        Some(crate::state::EvaluationRequest::OutsideCard(request)) => {
            outside_card::validate(cursor, request)?;
        }
        Some(crate::state::EvaluationRequest::ObjectSelection(request)) => {
            object_selection::validate(engine, cursor, request)?;
        }
        Some(crate::state::EvaluationRequest::Bidding(_)) => {
            bidding::validate(engine, cursor, evaluation)?;
        }
        Some(crate::state::EvaluationRequest::BoundedPlayerDraws(_)) => {}
        Some(crate::state::EvaluationRequest::SimultaneousSacrifice(request)) => {
            simultaneous_sacrifice::validate(engine, cursor, request)?;
        }
        Some(crate::state::EvaluationRequest::PlayersObjectSelection(request)) => {
            players_selection::validate(engine, cursor, request)?;
        }
        Some(crate::state::EvaluationRequest::PublicLibraryPiles(_)) => {
            public_library_piles::validate(engine, cursor)?;
        }
        Some(crate::state::EvaluationRequest::Vote(_)) => {
            voting::validate(engine, cursor)?;
        }
        Some(crate::state::EvaluationRequest::Clash(_)) => {
            clash::validate(engine, cursor)?;
        }
        Some(crate::state::EvaluationRequest::Discover(request)) => {
            discover::validate(engine, cursor, *request)?;
        }
        Some(crate::state::EvaluationRequest::EntryDevour(_)) => {
            devour::validate(engine, cursor)?;
        }
        Some(crate::state::EvaluationRequest::EntryInteger(request)) => {
            entry_integer::validate(engine, cursor, request)?;
        }
        Some(crate::state::EvaluationRequest::RegionCardMove(request)) => {
            region_card_move::validate(engine, cursor, *request)?;
        }
        Some(crate::state::EvaluationRequest::BasicLandSearch(request)) => {
            basic_land_search::validate(engine, cursor, *request)?;
        }
        Some(crate::state::EvaluationRequest::PerformBlight(request)) => {
            blight::validate(engine, cursor, *request)?;
        }
        Some(crate::state::EvaluationRequest::CloakSubset(player)) => {
            cloak_subset::validate(engine, cursor, *player)?;
        }
        Some(crate::state::EvaluationRequest::Populate(request)) => {
            populate::validate(engine, cursor, *request)?;
        }
        Some(crate::state::EvaluationRequest::ResourcePayment(request)) => {
            resource_payment::validate(engine, cursor, *request)?;
        }
        Some(crate::state::EvaluationRequest::Venture(request)) => {
            venture::validate(engine, cursor, *request)?;
        }
        Some(crate::state::EvaluationRequest::Proliferate(request)) => {
            proliferate::validate(engine, cursor, *request)?;
        }
        Some(crate::state::EvaluationRequest::LibraryTopChoice(request)) => {
            library_top::validate(engine, cursor, *request)?;
        }
        Some(crate::state::EvaluationRequest::Scry(request)) => {
            if explore::is_explore(engine, evaluation) {
                explore::validate(engine, cursor, request)?;
            } else {
                scry::validate(engine, cursor, request)?;
            }
        }
        Some(crate::state::EvaluationRequest::CounterPayment(request)) => {
            modal_counter_payment::validate(engine, cursor, evaluation, *request)?;
        }
        Some(crate::state::EvaluationRequest::ManaPayment(request)) => {
            mana_payment::validate(engine, cursor, evaluation, request)?;
        }
        Some(crate::state::EvaluationRequest::AdjustExistingCounters(request)) => {
            counter_adjustment::validate(engine, cursor, request)?;
        }
        Some(crate::state::EvaluationRequest::CounterChoice(request)) => {
            counter_choice::validate(engine, cursor, request)?;
        }
        Some(crate::state::EvaluationRequest::ValueChoice(request)) => {
            value_choice::validate(engine, cursor, *request)?;
        }
        Some(crate::state::EvaluationRequest::CounterDistribution(request)) => {
            counter_distribution::validate(engine, cursor, request)?;
        }
        Some(crate::state::EvaluationRequest::StackCopy(request)) => {
            stack_copy::validate(engine, cursor, request)?;
        }
        Some(crate::state::EvaluationRequest::Retarget(request)) => {
            retarget::validate(engine, cursor, request)?;
        }
        Some(crate::state::EvaluationRequest::AttackingCopies(request)) => {
            attacking_copy::validate(engine, cursor, request)?;
        }
        Some(crate::state::EvaluationRequest::Damage(request)) => {
            damage::validate(engine, cursor, request)?;
        }
        Some(crate::state::EvaluationRequest::DrawCast(request)) => {
            draw_cast::validate(engine, cursor, request)?;
        }
        Some(crate::state::EvaluationRequest::MiracleReveal { card, .. }) => {
            crate::game::miracle::draw::validate(engine, cursor, *card)?;
        }
        Some(crate::state::EvaluationRequest::Draw(request)) => {
            draw::validate(engine, cursor, *request)?;
        }
        Some(crate::state::EvaluationRequest::Discard(request)) => {
            discard::validate(engine, cursor, *request)?;
        }
        Some(crate::state::EvaluationRequest::ConniveDiscard(request)) => {
            discard::validate(
                engine,
                cursor,
                crate::state::DiscardInstruction {
                    player: request.player,
                    chooser: request.player,
                    count: request.count,
                    only_if_drawn: false,
                    revealed_spell_types: None,
                },
            )?;
        }
        Some(crate::state::EvaluationRequest::ConniveCounter(request)) => {
            connive::validate_counter(*request)?;
        }
        Some(crate::state::EvaluationRequest::PhaseOutSubset(request)) => {
            phase_out::validate(engine, cursor, request)?;
        }
        Some(crate::state::EvaluationRequest::CalledCoinSeries(request)) => {
            called_coins::validate(engine, cursor, *request)?;
        }
        Some(crate::state::EvaluationRequest::LibraryMillWalk(_)) => {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        Some(crate::state::EvaluationRequest::ObjectCoinFlips(_)) => {
            destruction::validate_bound(engine, cursor)?;
        }
        Some(crate::state::EvaluationRequest::RandomHandLife(request)) => {
            random_hand_life::validate(engine, cursor, *request)?;
        }
        Some(crate::state::EvaluationRequest::SourceChoice(request)) => {
            source_choice::validate(engine, cursor, *request)?;
        }
        Some(crate::state::EvaluationRequest::CoordinatedLandSelection(request)) => {
            coordinated_land_selection::validate_instruction(engine, request)?;
        }
        None if matches!(cursor.stage, InFlightStage::ObjectChoice { .. }) => {
            destruction::validate(engine, cursor)?;
        }
        None if matches!(
            cursor.stage,
            InFlightStage::ReplacementChoice {
                proposal: crate::game::in_flight::RuleReplacementProposal::Destruction { .. }
                    | crate::game::in_flight::RuleReplacementProposal::DeathZoneMove { .. },
                ..
            }
        ) =>
        {
            destruction::validate_bound(engine, cursor)?;
        }
        None if matches!(cursor.stage, InFlightStage::DiscardPlacementChoice { .. }) => {}
        None if commander::active(cursor) => {
            crate::game::commander_redirect::pending_choice(engine)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
        }
        None => return Err(EngineFault::InvalidInFlightCursor),
    }
    let (program, report) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if !clash_work::valid(evaluation, program, report.worst_case_work) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    evaluation
        .continuation
        .validate_for_program(program, report)
        .map_err(|_| EngineFault::InvalidInFlightCursor)
}

pub(in crate::game) enum Prefix {
    FinishInitial(InitialPlan),
    FinishRequest(BoundaryPlan),
    FinishDestruction {
        plan: BoundaryPlan,
        receipt: Option<destruction::Receipt>,
    },
    RefreshRequest(BoundaryPlan),
    ResumeHandRestock,
}

pub(in crate::game) fn run(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    mut evaluation: ProgramEvaluation,
    prefix: Option<Prefix>,
) -> MagicOutcome {
    // A returning card has no program: the release owns what follows.
    if matches!(
        engine.in_flight.as_ref().map(|cursor| cursor.subject),
        Some(InFlightSubject::ReturnEntry(_))
    ) {
        return crate::game::linked_exile::entry::advance(engine, meta, evaluation);
    }
    if prefix.is_none()
        && matches!(
            evaluation.requests.front(),
            Some(
                crate::state::EvaluationRequest::EntryInteger(_)
                    | crate::state::EvaluationRequest::EntryDevour(_)
            )
        )
    {
        match crate::game::each_player_put_permanent::staged_request(engine, object) {
            Ok(Some(_)) => return sequential_entry::resume(engine, meta, object, evaluation),
            Ok(None) => {}
            Err(error) => return faulted(error),
        }
    }
    let initial_remaining = match modal::remaining_work(engine.rules_query(), object, &evaluation) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let initial_clash_replenished_work = evaluation.clash_replenished_work;
    let preparation = Preparation {
        baseline: initial_remaining,
        state: engine.state.clone(),
        cause: CauseRef::Command(meta.command_id),
        available: crate::game::commander_redirect::evaluation_credit(engine),
        cursor: (prefix.is_some()
            || engine
                .in_flight
                .as_ref()
                .is_some_and(asks_before_instruction)
            || !evaluation.requests.is_empty()
            || evaluation.awaits_discard_placement)
            .then(|| engine.in_flight.clone())
            .flatten(),
    };
    let prepared = prepare(engine, object, &mut evaluation, prefix, preparation);
    let Prepared {
        initial,
        decision,
        retain_answers,
        yielded,
        remaining_credit,
        object,
        baseline: initial_remaining,
    } = match prepared {
        Ok(result) => result,
        Err(error) => return faulted(error),
    };
    if yielded {
        return work::begin(
            engine,
            meta,
            object,
            evaluation,
            initial,
            (initial_remaining, initial_clash_replenished_work),
            remaining_credit,
        );
    }
    let source = RulesSource::Object(ObjectReference::Live(object));
    if let Some((player, stage)) = decision {
        if matches!(stage, InFlightStage::Targets { .. })
            && crate::game::copy_spell_resolving::holds(engine, object)
        {
            return crate::game::copy_spell_resolving::suspend(
                engine, meta, object, initial, player, stage,
            );
        }
        if initial.mutations.is_empty() {
            return choice::continue_choice(engine, player, stage, evaluation, retain_answers);
        }
        let answers = engine
            .in_flight
            .as_ref()
            .filter(|_| retain_answers)
            .map(ResolutionAnswers::from_cursor)
            .unwrap_or_default();
        let outcome = engine.commit_resolution_pause_initial(
            meta,
            source,
            initial,
            ResolutionDecision {
                subject: InFlightSubject::ResolutionAbility(object),
                player,
                stage,
                mana_abilities: Vec::new(),
                special_mana: Vec::new(),
                evaluation: Some(evaluation),
                answers,
            },
        );
        choice::committed_outcome(engine, outcome)
    } else {
        // A paid trigger enters evaluation from a payment cursor that did not
        // yet contain an interpreter continuation. Mark that cursor as the
        // completed evaluation so commit clears it, and can restore it if the
        // boundary fails.
        if let Some(cursor) = engine.in_flight.as_mut()
            && cursor.subject == InFlightSubject::ResolutionAbility(object)
        {
            cursor.evaluation = Some(evaluation);
        }
        engine.commit_prepared_initial(meta, source, initial, Some(engine.priority_starter()))
    }
}

type Choice = (PlayerId, InFlightStage);

/// A value that was read after a move can still name the object that left. A
/// pending decision keeps the record of that object instead (rule 608.2h).
/// The work is linear in the retained values.
fn rebind_departed(engine: &MagicEngine, state: &MagicState, evaluation: &mut ProgramEvaluation) {
    let query = engine.query_environment().query(state);
    let Ok(()) = evaluation
        .continuation
        .try_map_information_references(|reference| {
            // A reference with no record stays as it is.
            let _ = query.resume_information_reference(reference);
            Ok::<(), std::convert::Infallible>(())
        });
}

pub(in crate::game) fn resolution_prefix(view: &MagicEngine, object: ObjectId) -> BoundaryPlan {
    BoundaryPlan {
        before: (!view.rules_query().is_resolving_object(object))
            .then(|| crate::game::resolve::start_resolving(view, object))
            .into_iter()
            .collect(),
        ..BoundaryPlan::default()
    }
}

/// Whether the answer of this cursor evaluates the next instruction again, so
/// that the instruction reads the answer.
fn asks_before_instruction(cursor: &InFlightAction) -> bool {
    token_order::active(cursor) || commander::active(cursor)
}

struct Prepared {
    initial: InitialPlan,
    decision: Option<Choice>,
    retain_answers: bool,
    yielded: bool,
    remaining_credit: u64,
    /// The object that resolves when the preparation stops: an event body
    /// replaces the resolution that waits for it.
    object: ObjectId,
    baseline: u64,
}

struct Preparation {
    baseline: u64,
    state: MagicState,
    cause: CauseRef,
    available: u64,
    cursor: Option<InFlightAction>,
}

fn prepare(
    engine: &mut MagicEngine,
    mut object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    mut pending: Option<Prefix>,
    preparation: Preparation,
) -> Result<Prepared, EngineFault> {
    let Preparation {
        mut baseline,
        mut state,
        mut cause,
        mut available,
        mut cursor,
    } = preparation;
    let mut initial = InitialPlan::default();
    let mut retain_answers = cursor.as_ref().is_some_and(asks_before_instruction)
        || !evaluation.requests.is_empty()
        || evaluation.awaits_discard_placement
        || matches!(pending, Some(Prefix::ResumeHandRestock));
    loop {
        let refreshing = matches!(pending, Some(Prefix::RefreshRequest(_)));
        // The prefix has no part in the pending request's replacement chain.
        // Stage it without that request's answers, then restore them for refresh.
        let refreshed_cursor = if refreshing { cursor.take() } else { None };
        let previous_information = state.last_known.len();
        let previous_requests = evaluation.requests.len();
        let before_work = evaluation
            .continuation
            .state
            .remaining_work
            .checked_add(evaluation.completed_mode_credit)
            .ok_or(EngineFault::ProgramEvaluation)?;
        let before_coins = object_coins::charged(evaluation);
        let before_mill = library_mill::charged(evaluation);
        let before_replenished = evaluation.clash_replenished_work;
        let answering = cursor.as_ref().is_some_and(commander::active);
        let held = (evaluation.awaits_discard_placement || answering)
            .then(|| cursor.clone())
            .flatten();
        // One plan can hold the moves of several resolutions, but it commits
        // with one source. Each exile names its own record here (rule 607.2).
        let record = super::exile_record::holder(
            &state,
            &engine.pack,
            &RulesSource::Object(ObjectReference::Live(object)),
        );
        let records_before =
            crate::game::event_body::waiting_count(engine.query_environment().query(&state));
        let mut body = None;
        let mut step = engine.query_staged_state_with_cursor(state, cursor.take(), |view| {
            body = performed_totals::body_player(view, object);
            if let Some(Prefix::FinishInitial(initial)) = pending.as_ref() {
                let initial = initial.clone();
                pending = None;
                let (state, events) = view.preview_initial_mutations(
                    &view.state,
                    RulesSource::Object(ObjectReference::Live(object)),
                    cause,
                    initial.mutations.clone(),
                )?;
                movement_result::observe(view, evaluation, &events)?;
                return Ok(Step {
                    state,
                    initial,
                    events,
                    decision: None,
                    pending: None,
                    complete: false,
                    work_required: None,
                });
            }
            match pending.take() {
                Some(Prefix::FinishDestruction { plan, receipt }) => {
                    destruction::finish(view, object, evaluation, cause, plan, receipt)
                }
                Some(Prefix::FinishRequest(plan) | Prefix::RefreshRequest(plan)) => {
                    stage(view, object, cause, plan).map(|(state, initial, events)| Step {
                        state,
                        initial,
                        events,
                        decision: None,
                        pending: None,
                        complete: false,
                        work_required: None,
                    })
                }
                Some(Prefix::FinishInitial(_)) => unreachable!("initial prefix handled above"),
                Some(Prefix::ResumeHandRestock) | None => {
                    let context = context::Context::load(view.rules_query(), object)?;
                    evaluate_step(view, object, &context, evaluation, cause, available, false)
                }
            }
        })?;
        movement_result::observe_answered(engine, evaluation, &step.events)?;
        creation_result::observe(engine, evaluation, &step.events)?;
        discard_receipt::observe(engine, evaluation, &step.events)?;
        performed_totals::observe(engine, evaluation, body, &step.events)?;
        let after_work = evaluation
            .continuation
            .state
            .remaining_work
            .checked_add(evaluation.completed_mode_credit)
            .ok_or(EngineFault::ProgramEvaluation)?;
        let charged = clash_work::charged(
            before_work,
            before_replenished,
            after_work,
            evaluation.clash_replenished_work,
        )
        .ok_or(EngineFault::ProgramEvaluation)?;
        available = available
            .checked_sub(charged)
            .and_then(|credit| {
                credit.checked_sub(object_coins::charged(evaluation).saturating_sub(before_coins))
            })
            .and_then(|credit| {
                credit.checked_sub(library_mill::charged(evaluation).saturating_sub(before_mill))
            })
            .ok_or(EngineFault::ProgramEvaluation)?;
        if !step.complete
            && evaluation.requests.is_empty()
            && evaluation.continuation.cursor.complete
        {
            let query = super::query::RulesQuery::new(
                &step.state,
                &engine.pack,
                &engine.characteristic_rules,
            );
            let context = context::Context::load(query, object)?;
            if let Some(mut next) = modal::next(query, &context, evaluation)? {
                next.caller = evaluation.caller.take();
                *evaluation = next;
            }
        }
        // Successful zone transitions append immutable information. Rebind only
        // after that epoch changes, before a decision or work slice can persist.
        if step.state.last_known.len() != previous_information {
            let query = engine.query_environment().query(&step.state);
            evaluation
                .continuation
                .try_map_information_references(|reference| {
                    query
                        .resume_information_reference(reference)
                        .ok_or(EngineFault::ProgramEvaluation)
                })?;
        } else if step.decision.is_some() {
            rebind_departed(engine, &step.state, evaluation);
        }
        if let Some(event) = step.events.last() {
            cause = CauseRef::Event(event.sequence);
        }
        if let Some(host) = record {
            for mutation in &mut step.initial.mutations {
                if let InitialMutation::ZoneChanges(requests) = mutation {
                    super::exile_record::mark(&step.state, requests, host);
                }
            }
        }
        initial.mutations.extend(step.initial.mutations);
        initial
            .mana_activations
            .extend(step.initial.mana_activations);
        if evaluation.requests.len() < previous_requests {
            // A post-request decision (such as where to discard the drawn
            // card) must not inherit answers from the completed draw.
            retain_answers = false;
        }
        // The answers of a held discard or move are in the cursor, which a
        // work slice does not keep. The answering command repeats the bounded
        // instructions before it, so it takes their work itself.
        if (evaluation.awaits_discard_placement || answering)
            && let Some(required) = step.work_required
        {
            available = available.max(required);
            state = step.state;
            cursor = held;
            continue;
        }
        // The next owner of the same move answers beside the earlier ones. No
        // other question inherits their answers.
        if answering
            && step
                .decision
                .as_ref()
                .is_none_or(|(_, stage)| !commander::asks(stage))
        {
            retain_answers = false;
        }
        let mut next_state = step.state;
        let stopped = step.decision.is_some() || step.work_required.is_some();
        // A resolution that ends a body goes on with the resolution that
        // waits for it.
        let returned = step.complete && !stopped && evaluation.caller.is_some();
        if returned {
            let switched = body::leave(engine, next_state, evaluation, cause, &mut baseline)?;
            next_state = switched.state;
            object = switched.object;
            if let Some(event) = switched.events.last() {
                cause = CauseRef::Event(event.sequence);
            }
            initial.mutations.extend(switched.initial.mutations);
        }
        // An event body runs directly after its event. The last instruction
        // leaves its body to the resolution's end.
        let goes_on = !stopped
            && step.pending.is_none()
            && (evaluation.requests.is_empty() || draw::awaits_retained_draw(evaluation))
            && !evaluation.continuation.cursor.complete;
        // A record does not start another record that the same event made:
        // those resolve one after the other.
        let takes_next = returned || {
            let query = engine.query_environment().query(&next_state);
            !crate::game::event_body::resolves(query, object)
                || crate::game::event_body::waiting_count(query) > records_before
        };
        if goes_on && takes_next {
            let (kept, switched) =
                body::enter(engine, next_state, object, evaluation, cause, &mut baseline)?;
            next_state = kept;
            if let Some(switched) = switched {
                next_state = switched.state;
                object = switched.object;
                if let Some(event) = switched.events.last() {
                    cause = CauseRef::Event(event.sequence);
                }
                initial.mutations.extend(switched.initial.mutations);
            }
        }
        if (step.complete && !returned) || stopped {
            if step.decision.is_some() {
                resource_payment::refresh_departed_players(engine, next_state, object, evaluation);
            }
            return Ok(Prepared {
                initial,
                decision: step.decision,
                retain_answers,
                yielded: step.work_required.is_some(),
                remaining_credit: available,
                object,
                baseline,
            });
        }
        // Finishing a request consumes its choices even if replacement removed
        // its entire event stream. Later instructions start with no answers.
        if !refreshing {
            retain_answers = false;
        }
        cursor = refreshed_cursor;
        state = next_state;
        pending = step.pending.map(Prefix::FinishRequest);
    }
}

pub(in crate::game) struct Step {
    pub(in crate::game) state: MagicState,
    pub(in crate::game) initial: InitialPlan,
    pub(in crate::game) events: Vec<CommittedEvent>,
    pub(in crate::game) decision: Option<Choice>,
    pub(in crate::game) pending: Option<BoundaryPlan>,
    pub(in crate::game) complete: bool,
    pub(in crate::game) work_required: Option<u64>,
}

/// A die roll and an exploration each commit a public event before the next
/// instruction reads it.
fn stage_public_action(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    effects: &[super::evaluator::ProgramEffect],
) -> Result<Option<Step>, EngineFault> {
    if let [
        super::evaluator::ProgramEffect::RollDie {
            player,
            sides,
            dice,
        },
    ] = effects
    {
        let roll = (*player, *sides, *dice);
        return die::step(view, object, evaluation, cause, roll).map(Some);
    }
    if let [super::evaluator::ProgramEffect::RollPlanarDie { player }] = effects {
        return planar::step(view, object, cause, *player).map(Some);
    }
    if let [
        super::evaluator::ProgramEffect::RollDice {
            player,
            sides,
            dice,
        },
    ] = effects
    {
        let roll = (*player, *sides, *dice);
        return die::several(view, object, evaluation, cause, roll).map(Some);
    }
    if let [
        super::evaluator::ProgramEffect::FlipCoins {
            count,
            caller,
            calls,
            until_loss,
        },
    ] = effects
    {
        if let (Some(player), true) = (caller, *until_loss) {
            let request = called_coins::instruction(view, evaluation, *player)?;
            evaluation
                .requests
                .push_back(crate::state::EvaluationRequest::CalledCoinSeries(request));
            return called_coins::step(view, object, cause, request).map(Some);
        }
        let flips = (*count, *caller, calls.as_slice());
        return coins::step(view, object, evaluation, cause, flips).map(Some);
    }
    if let [
        super::evaluator::ProgramEffect::CoreAction(super::evaluator::CoreActionEffect::Explore {
            explorer,
        }),
    ] = effects
    {
        return explore::step(view, object, evaluation, cause, explorer).map(Some);
    }
    if let [
        super::evaluator::ProgramEffect::CoreAction(super::evaluator::CoreActionEffect::Connive {
            creature: crate::state::TargetRef::Object(creature),
            player,
            count: 1..,
        }),
    ] = effects
    {
        let connive = vizier_content_magic::ReplacedAction::Connive;
        let subject = (*creature, *player);
        return crate::game::action_replacement::step(view, object, cause, connive, subject);
    }
    Ok(None)
}

fn stage_hand_or_cipher(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    effects: &[super::evaluator::ProgramEffect],
) -> Result<Option<Step>, EngineFault> {
    if let [
        super::evaluator::ProgramEffect::CoreAction(
            super::evaluator::CoreActionEffect::MoveHandsToLibraries {
                players,
                mode: vizier_rules::HandLibraryTransfer::HandWithRestock,
                maximum,
            },
        ),
    ] = effects
    {
        return shuffle_hands::step(
            view,
            object,
            evaluation,
            cause,
            players,
            usize::from(*maximum),
        )
        .map(Some);
    }
    if let [
        super::evaluator::ProgramEffect::CoreAction(
            super::evaluator::CoreActionEffect::DiscardHands {
                players,
                restock_bonus: Some(bonus),
            },
        ),
    ] = effects
    {
        let [player] = players.as_slice() else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        return shuffle_hands::discard_step(view, object, evaluation, cause, *player, *bonus)
            .map(Some);
    }
    if matches!(effects, [super::evaluator::ProgramEffect::CipherEncode]) {
        return cipher::step(view, object, evaluation, cause).map(Some);
    }
    Ok(None)
}

/// Whether the resolving object mills.
pub(in crate::game) fn resolving_mills(engine: &MagicEngine) -> Result<bool, EngineFault> {
    let Some(object) = super::life_replacement::pending_stack_object(engine) else {
        return Ok(false);
    };
    let query = engine.rules_query();
    // A permanent spell has no instructions of its own, so it mills nothing.
    let permanent_spell = query.resolution_object(object).is_some_and(|state| {
        matches!(state.role, crate::state::ObjectRole::Spell(_))
            && state
                .representation
                .card_like()
                .is_some_and(|card| engine.pack.spell_ability_of_face(card.face.face).is_none())
    });
    if permanent_spell {
        return Ok(false);
    }
    let context = context::Context::load(query, object)?;
    program_mills(engine, context.program())
}

/// Whether a program mills: it names the player who mills on a selection.
pub(in crate::game) fn program_mills(
    engine: &MagicEngine,
    program: vizier_content_magic::ProgramId,
) -> Result<bool, EngineFault> {
    fn mills(operations: &[vizier_rules::Operation]) -> bool {
        use vizier_rules::{Operation, SelectorKind};
        operations.iter().any(|operation| {
            if let Operation::Select {
                selector: SelectorKind::TopObjectsInRegion | SelectorKind::TopLibraryCardsOfPlayers,
                inputs,
                ..
            } = operation
            {
                return inputs.len() == 3;
            }
            if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                return mills(then_operations) || mills(else_operations);
            }
            if let Operation::ForEach { operations, .. }
            | Operation::Simultaneous { operations, .. }
            | Operation::ProposeZoneMoveThen { operations, .. } = operation
            {
                return mills(operations);
            }
            false
        })
    }
    let (program, _) = engine
        .pack
        .verified_program(program)
        .ok_or(EngineFault::AbilityProgram)?;
    Ok(mills(&program.operations))
}

/// The entry of a planned permanent asks a decision. The resolving marker
/// commits before the prompt.
fn request_entry_decision(
    view: &MagicEngine,
    object: ObjectId,
    context: &context::Context<'_>,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    (effects, complete, reconstructing_entry): (&[super::evaluator::ProgramEffect], bool, bool),
) -> Result<Step, EngineFault> {
    let copy_answers = evaluation.entry_copy_answers.clone();
    // The resolving marker commits before the entry prompt. Plan future
    // entries in that state so their timestamps follow the public prefix.
    let prefix = resolution_prefix(view, object);
    let commits_prefix = !prefix.before.is_empty();
    let (state, _, _) = stage_prepared(view, object, cause, prefix)?;
    let mut entry_view = view.clone();
    entry_view.state = state;
    // Opening an entry decision commits a command boundary even when an
    // earlier instruction already installed the resolving marker. A dry
    // reconstruction starts after that boundary and must not reserve it again.
    if commits_prefix || !reconstructing_entry {
        entry_view.state.next_timestamp = crate::state::Timestamp(
            entry_view
                .state
                .next_timestamp
                .0
                .checked_add(1)
                .ok_or(EngineFault::InvalidResolutionEffect)?,
        );
    }
    let entry_plan =
        context.plan_evaluation(&entry_view, object, evaluation, effects.to_vec(), complete)?;
    let Err(mut request) = freeze_entry_plan(
        &entry_view,
        initial_mutations(entry_plan),
        complete,
        &copy_answers,
    )?
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    entry_recorded::record_answer(&entry_view, evaluation, &mut request)?;
    if let crate::state::EvaluationRequest::EntryInteger(entry) = &request {
        entry_copy::refuse_unreplayable(&entry_view, evaluation, entry, &copy_answers)?;
    }
    evaluation.requests.push_back(request);
    request::step(view, object, context, evaluation, cause)
}

fn evaluate_step(
    view: &MagicEngine,
    object: ObjectId,
    context: &context::Context<'_>,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    available: u64,
    reconstructing_entry: bool,
) -> Result<Step, EngineFault> {
    // A held discard has not happened: evaluate its instructions again, and
    // the planner reads the answered placement. The mark stays while work
    // slices end before those instructions.
    if !evaluation.awaits_discard_placement
        && let Some(cursor) = &view.in_flight
        && let InFlightStage::DiscardPlacementChoice { cards, .. } = &cursor.stage
    {
        if let Some(bonus) = shuffle_hands::discard_bonus(view, evaluation) {
            let player = cursor.decision_player;
            return shuffle_hands::discard_step(view, object, evaluation, cause, player, bonus);
        }
        return discard::refresh_placement(view, object, cause, cards, evaluation);
    }
    if object_coins::pending(evaluation).is_some() {
        return object_coins::step(view, object, evaluation, cause, available);
    }
    if library_mill::pending(evaluation).is_some() {
        return library_mill::step(view, object, context, evaluation, cause, available);
    }
    if !evaluation.requests.is_empty() {
        let mut step = request::step(view, object, context, evaluation, cause)?;
        if step.decision.is_some() {
            shuffle_hands::persist(view, object, evaluation, cause, &mut step)?;
        }
        return Ok(step);
    }
    let before = evaluation.clone();
    let step = evaluate_instruction(
        view,
        object,
        context,
        (evaluation, &before),
        cause,
        available,
        reconstructing_entry,
    )?;
    commander::hold(view, object, context, (evaluation, before), cause, step)
}

/// The next instruction with an effect. `before` is the evaluation that has
/// not yet reached it.
fn evaluate_instruction(
    view: &MagicEngine,
    object: ObjectId,
    context: &context::Context<'_>,
    (evaluation, before): (&mut ProgramEvaluation, &ProgramEvaluation),
    cause: CauseRef,
    available: u64,
    reconstructing_entry: bool,
) -> Result<Step, EngineFault> {
    let mut chunk = context.resume(view.rules_query(), object, evaluation, available)?;
    if !matches!(chunk.stop, super::evaluator::sequence::Stop::Work { .. }) {
        evaluation.awaits_discard_placement = false;
    }
    if let Some(step) = stage_hand_or_cipher(view, object, evaluation, cause, &chunk.effects)? {
        return Ok(step);
    }
    if let super::evaluator::sequence::Stop::Work { required } = chunk.stop {
        if !chunk.effects.is_empty() {
            return Err(EngineFault::ProgramEvaluation);
        }
        return Ok(Step {
            state: view.state.clone(),
            initial: InitialPlan::default(),
            events: Vec::new(),
            decision: None,
            pending: None,
            complete: false,
            work_required: Some(required),
        });
    }
    // Targets are checked once, before the first effect (rule 608.2b), and the
    // resolution entry point does that. A later chunk can find them all
    // illegal because of what this resolution did, and the spell goes on. A
    // mode or a spliced text checks its own targets as it starts.
    if chunk.fizzled
        && (evaluation.mode_ordinal.is_some()
            || evaluation.splice_ordinal.is_some()
            || matches!(context, context::Context::Spell { spell, .. } if !spell.choices.splices().is_empty()))
    {
        chunk.effects.clear();
        chunk.complete = true;
    }
    if let Some(step) = stage_public_action(view, object, evaluation, cause, &chunk.effects)? {
        return Ok(step);
    }
    let mut resolving_copies = Vec::new();
    match crate::game::copy_spell_resolving::reached(view, object, &chunk.effects)? {
        Some(crate::game::copy_spell_resolving::Reached::Ask(step)) => {
            // The answer ends the spell, so no mode can be left.
            if modal::next(view.rules_query(), context, evaluation)?.is_some() {
                return Err(EngineFault::ProgramEvaluation);
            }
            return Ok(*step);
        }
        Some(crate::game::copy_spell_resolving::Reached::Make(created)) => {
            resolving_copies = created;
            chunk.effects.clear();
        }
        None => {}
    }
    if let [
        super::evaluator::ProgramEffect::CoreAction(
            super::evaluator::CoreActionEffect::ObjectSetZoneChange {
                objects,
                procedure:
                    super::evaluator::ObjectSetZoneChange::ExileAndReturnAtNextEndStep { ability },
            },
        ),
    ] = chunk.effects.as_slice()
    {
        let mut step = selected_exile::stage_selected_and_schedule(
            view, object, evaluation, objects, *ability, cause,
        )?;
        step.complete =
            chunk.complete && modal::next(view.rules_query(), context, evaluation)?.is_none();
        return Ok(step);
    }
    if let Some(step) = destruction::step(view, object, evaluation, before, cause, &chunk.effects)?
    {
        return Ok(step);
    }
    let binding_movement = movement_result::plan(view, &mut chunk.effects)?;
    if matches!(
        context,
        context::Context::Spell { .. } | context::Context::Ability(_)
    ) && let Some(payment) =
        modal_counter_payment::evaluated_request(view, evaluation, &chunk.effects)
    {
        evaluation
            .requests
            .push_back(crate::state::EvaluationRequest::CounterPayment(payment));
        return request::step(view, object, context, evaluation, cause);
    }
    if let [
        super::evaluator::ProgramEffect::SampleUncalledCoinsPerObject {
            objects,
            regeneration_allowed,
        },
    ] = chunk.effects.as_slice()
    {
        object_coins::terminal(view, evaluation)?;
        evaluation
            .requests
            .push_back(crate::state::EvaluationRequest::ObjectCoinFlips(
                object_coins::instruction(objects, context.controller(), *regeneration_allowed)?,
            ));
        return Ok(Step {
            state: view.state.clone(),
            initial: InitialPlan::default(),
            events: Vec::new(),
            decision: None,
            pending: None,
            complete: false,
            work_required: None,
        });
    }
    if let Some(step) = library_mill::begin(view, context.controller(), evaluation, &chunk.effects)?
    {
        return Ok(step);
    }
    if crate::game::crafted_attack_selection::open(
        view,
        object,
        context.controller(),
        evaluation,
        &chunk.effects,
    )? {
        return request::step(view, object, context, evaluation, cause);
    }
    if let Some(step) = crate::game::milled_card_selection::begin(
        view,
        object,
        context.controller(),
        evaluation,
        cause,
        &chunk.effects,
    )? {
        return Ok(step);
    }
    if let Some(requests) = counter_distribution::copied_requests(view, object, &chunk.effects)?
        .or_else(|| request::evaluated_requests(&chunk.effects, context.controller()))
    {
        evaluation.requests = requests;
        request::validate(view, evaluation)?;
        if !evaluation.requests.is_empty() {
            return request::step(view, object, context, evaluation, cause);
        }
        chunk.effects.clear();
    }
    if chunk.complete && modal::next(view.rules_query(), context, evaluation)?.is_some() {
        chunk.complete = false;
    }
    let mut plan = context.plan_evaluation(
        view,
        object,
        evaluation,
        chunk.effects.clone(),
        chunk.complete,
    )?;
    counter_receipt::attribute(view, evaluation, &chunk.effects, &mut plan)?;
    plan.before.extend(resolving_copies);
    if let Some(order) =
        crate::game::counted_replacement::evaluated_creation(view, &plan, None, &[])?
    {
        let super::in_flight::RuleReplacementProposal::TokenCreation { player, .. } =
            order.proposal
        else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        evaluation.clone_from(before);
        let (state, initial, events) =
            stage_prepared(view, object, cause, resolution_prefix(view, object))?;
        return Ok(Step {
            state,
            initial,
            events,
            decision: Some((
                player,
                InFlightStage::ReplacementChoice {
                    proposal: order.proposal,
                    options: order.options,
                },
            )),
            pending: None,
            complete: false,
            work_required: None,
        });
    }
    let copy_answers = evaluation.entry_copy_answers.clone();
    if freeze_entry_plan(
        view,
        initial_mutations(plan.clone()),
        chunk.complete,
        &copy_answers,
    )?
    .is_err()
    {
        let planned = (
            chunk.effects.as_slice(),
            chunk.complete,
            reconstructing_entry,
        );
        return request_entry_decision(view, object, context, evaluation, cause, planned);
    }
    if !evaluation.entry_copy_answers.is_empty() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut step = held_discard::step(view, object, cause, plan, evaluation, before)?;
    if step.decision.is_none() {
        if binding_movement {
            movement_result::observe(view, evaluation, &step.events)?;
        }
        counter_receipt::observe(view, object, evaluation, &chunk.effects, &step.events)?;
        sacrifice_receipt::observe(view, evaluation, &chunk.effects, &step.events)?;
        step.complete = chunk.complete;
    }
    Ok(step)
}

#[path = "resolution_evaluation_body.rs"]
mod body;
pub(in crate::game) use body::same_read;

#[path = "resolution_evaluation_counter_receipt.rs"]
mod counter_receipt;

#[path = "resolution_evaluation_token_order.rs"]
pub(in crate::game) mod token_order;

#[path = "resolution_evaluation_creation_result.rs"]
mod creation_result;
#[path = "resolution_evaluation_discard_receipt.rs"]
mod discard_receipt;
#[path = "resolution_evaluation_held_discard.rs"]
mod held_discard;
#[path = "resolution_evaluation_performed_totals.rs"]
mod performed_totals;

#[path = "resolution_evaluation_movement_result.rs"]
mod movement_result;
#[path = "resolution_evaluation_sacrifice_receipt.rs"]
mod sacrifice_receipt;

fn stage(
    view: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    plan: BoundaryPlan,
) -> Result<(MagicState, InitialPlan, Vec<CommittedEvent>), EngineFault> {
    let BoundaryPreparation::Ready(plan) = view.prepare_boundary_plan(plan)? else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    stage_prepared(view, object, cause, *plan)
}

pub(in crate::game) fn stage_prepared(
    view: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    plan: BoundaryPlan,
) -> Result<(MagicState, InitialPlan, Vec<CommittedEvent>), EngineFault> {
    let mut initial = initial_mutations(plan);
    crate::game::commander_redirect::redirect_answered(view, &mut initial.mutations)?;
    // A question that reaches this point has no continuation: refuse it.
    entry_integer::admit_unasked(view, &mut initial.mutations)?;
    let preview = |mutations: &[InitialMutation]| {
        view.preview_initial_mutations(
            &view.state,
            RulesSource::Object(ObjectReference::Live(object)),
            cause,
            mutations.to_vec(),
        )
    };
    let (mut state, mut events) = preview(&initial.mutations)?;
    let tokens = library_tokens(view, &events);
    if !tokens.is_empty() {
        initial.mutations.push(InitialMutation::ZoneChanges(tokens));
        (state, events) = preview(&initial.mutations)?;
    }
    Ok((state, initial, events))
}

/// The tokens that the events put into a library. They cease to exist on
/// becoming part of it (ruling on The Great Aurora), so a later instruction of
/// the same resolution finds only cards there (rules 111.6 and 111.7). The
/// state-based action comes only after the resolution (rule 704.4).
///
/// Work: one pass over the moved objects.
fn library_tokens(view: &MagicEngine, events: &[CommittedEvent]) -> Vec<ZoneChangeRequest> {
    let regions = &view.active_game().regions;
    events
        .iter()
        .filter_map(|event| {
            let MagicEventKind::ZoneChanged(batch) = &event.kind else {
                return None;
            };
            Some(&batch.transitions)
        })
        .flatten()
        .flat_map(|transition| &transition.successors)
        .filter(|successor| {
            successor.object.is_token()
                && regions
                    .get(successor.object.location.region)
                    .is_some_and(|region| region.kind == ZoneKind::Library)
        })
        .map(|successor| ZoneChangeRequest::retire(successor.object.id))
        .collect()
}

fn observe_draw(
    view: &MagicEngine,
    step: &mut Step,
    player: PlayerId,
    mask: u8,
) -> Result<(), EngineFault> {
    let drawn = step
        .events
        .iter()
        .filter_map(|event| match &event.kind {
            MagicEventKind::CardsDrawn {
                player: recipient,
                cards,
                ..
            } if *recipient == player => Some(cards),
            _ => None,
        })
        .flat_map(|cards| &cards.transitions)
        .flat_map(|transition| &transition.successors)
        .map(|successor| successor.object.id)
        .collect::<Vec<_>>();
    let card = match drawn.as_slice() {
        [] => return Ok(()),
        [card] => *card,
        _ => return Err(EngineFault::InvalidResolutionEffect),
    };
    if super::draw::card_types_allowed(
        &step.state,
        &view.pack,
        &view.characteristic_rules,
        card,
        mask,
    )? {
        return Ok(());
    }
    let query = view.query_environment().query(&step.state);
    if let Some(source) = super::discard_replacement::discard_source(query, player)? {
        step.decision = Some((
            player,
            InFlightStage::DiscardPlacementChoice {
                source: Some(source),
                cards: vec![card],
            },
        ));
    } else {
        let request = super::discard_replacement::request(query, &ObjectReference::Live(card))?
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        step.pending = Some(BoundaryPlan {
            zone_change_batches: vec![vec![request]],
            ..BoundaryPlan::default()
        });
    }
    Ok(())
}

pub(in crate::game) fn pending_resource_payment(engine: &MagicEngine) -> bool {
    resource_payment::pending(engine)
}

pub(in crate::game) use resource_payment::{
    choice_with_history as resource_payment_choice, ordinal as resource_payment_ordinal,
    rebuild as rebuild_resource_payment,
};

pub(in crate::game) fn freeze_entry_plan(
    view: &MagicEngine,
    initial: InitialPlan,
    complete: bool,
    copy_answers: &[Option<ObjectId>],
) -> Result<Result<InitialPlan, crate::state::EvaluationRequest>, EngineFault> {
    let initial = match entry_integer::freeze_initial(view, initial, complete, copy_answers)? {
        Ok(initial) => initial,
        Err(request) => return Ok(Err(crate::state::EvaluationRequest::EntryInteger(request))),
    };
    Ok(match devour::freeze_initial(view, initial, complete)? {
        Ok(initial) => Ok(initial),
        Err(request) => Err(crate::state::EvaluationRequest::EntryDevour(request)),
    })
}

pub(in crate::game) use request_prefix::rebuild_library_choice as rebuild_library_choice_prefix;

#[path = "resolution_evaluation_converge_discard_prefix.rs"]
mod converge_discard_prefix;
