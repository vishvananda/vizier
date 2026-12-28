//! Facade over `vizier-magic-evaluator`, preserving `crate::game::evaluator::*` paths.

pub(crate) use vizier_magic_evaluator::*;
pub use vizier_magic_evaluator::{EvaluationError, RegionObjectKnowledge};

/// The recorded choice of this kind on `object`, live or last known.
pub(in crate::game) fn chosen_quality(
    state: &crate::state::MagicState,
    pack: &crate::CardPack,
    object: &crate::state::ObjectState,
    kind: vizier_rules::EntryValueKind,
) -> Option<ChosenQuality> {
    vizier_magic_evaluator::chosen_quality_with(state, object, kind, |card_type| {
        pack.region_card_type_id(card_type)
    })
}

#[cfg(test)]
#[path = "evaluator_activation_count_tests.rs"]
mod activation_count_tests;
#[cfg(test)]
#[path = "evaluator_attached_object_move_tests.rs"]
mod attached_object_move_tests;
#[cfg(test)]
#[path = "evaluator_attack_requirement_tests.rs"]
mod attack_requirement_tests;
#[cfg(test)]
#[path = "evaluator_combat_assignment_tests.rs"]
mod combat_assignment_tests;
#[cfg(test)]
#[path = "evaluator_combat_payment_tests.rs"]
mod combat_payment_tests;
#[cfg(test)]
#[path = "evaluator_copy_tests.rs"]
mod copy_tests;
#[cfg(test)]
#[path = "evaluator_counter_payment_tests.rs"]
mod counter_payment_tests;
#[cfg(test)]
#[path = "evaluator_damage_death_replacement_tests.rs"]
mod damage_death_replacement_tests;
#[cfg(test)]
#[path = "evaluator_damage_result_tests.rs"]
mod damage_result_tests;
#[cfg(test)]
#[path = "evaluator_destruction_count_damage_tests.rs"]
mod destruction_count_damage_tests;
#[cfg(test)]
#[path = "evaluator_discard_action_tests.rs"]
mod discard_action_tests;
#[cfg(test)]
#[path = "evaluator_equalization_tests.rs"]
mod equalization_tests;
#[cfg(test)]
#[path = "evaluator_forced_mana_transfer_tests.rs"]
mod forced_mana_transfer_tests;
#[cfg(test)]
#[path = "evaluator_life_paid_mana_tests.rs"]
mod life_paid_mana_tests;
#[cfg(test)]
#[path = "evaluator_marked_land_tests.rs"]
mod marked_land_tests;
#[cfg(test)]
#[path = "evaluator_megamorph_tests.rs"]
mod megamorph_tests;
#[cfg(test)]
#[path = "evaluator_optional_destruction_tests.rs"]
mod optional_destruction_tests;
#[cfg(test)]
#[path = "evaluator_ordered_resolution_action_tests.rs"]
mod ordered_resolution_action_tests;
#[cfg(test)]
#[path = "evaluator_owner_action_tests.rs"]
mod owner_action_tests;
#[cfg(test)]
#[path = "evaluator_phase_mana_tests.rs"]
mod phase_mana_tests;
#[cfg(test)]
#[path = "evaluator_prevention_tests.rs"]
mod prevention_tests;
#[cfg(test)]
#[path = "evaluator_procedure_operand_tests.rs"]
mod procedure_operand_tests;
#[cfg(test)]
#[path = "evaluator_proposal_tests.rs"]
mod proposal_tests;
#[cfg(test)]
#[path = "evaluator_public_decision_tests.rs"]
mod public_decision_tests;
#[cfg(test)]
#[path = "evaluator_random_outcome_tests.rs"]
mod random_outcome_tests;
#[cfg(test)]
#[path = "evaluator_sacrifice_objects_tests.rs"]
mod sacrifice_objects_tests;
#[cfg(test)]
#[path = "evaluator_schedule_tests.rs"]
mod schedule_tests;
#[cfg(test)]
#[path = "evaluator_selection_tests.rs"]
mod selection_tests;
#[cfg(test)]
#[path = "evaluator_sequence_tests.rs"]
mod sequence_tests;
#[cfg(test)]
#[path = "evaluator_source_counter_life_tests.rs"]
mod source_counter_life_tests;
#[cfg(test)]
#[path = "evaluator_target_player_mana_tests.rs"]
mod target_player_mana_tests;
#[cfg(test)]
#[path = "evaluator_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "evaluator_trigger_condition_tests.rs"]
mod trigger_condition_tests;
#[cfg(test)]
#[path = "evaluator_turn_damage_tests.rs"]
mod turn_damage_tests;
#[cfg(test)]
#[path = "evaluator_work_tests.rs"]
mod work_tests;

#[cfg(test)]
#[path = "evaluator_action_populate_tests.rs"]
mod action_populate_tests;
#[cfg(test)]
#[path = "evaluator_selection_attached_lki_tests.rs"]
mod selection_attached_lki_tests;
#[cfg(test)]
#[path = "evaluator_selection_card_names_tests.rs"]
mod selection_card_names_tests;
