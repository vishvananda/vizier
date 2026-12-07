//! Attached-Aura trigger owners' contract tests.
use super::{
    attached_death_token, attached_end_step_damage, entry_mill_aura, entry_unattach_equipment,
};

pub(crate) fn assert_attached_aura_trigger_contracts() {
    crate::compiler_damage_trigger_attached::tests::attached_damage_is_proposed_to_the_captured_creature();
    crate::compiler_damage_trigger_attached::tests::attached_damage_controller_is_queried_from_the_captured_creature();
    crate::compiler_triggers::attached_attack_damage::tests::extra_arms_oracle_compiles_and_renders_the_attack_trigger();
    crate::compiler_triggers::attached_damage_received_life::tests::soul_link_oracle_compiles_as_two_damage_triggers();
    crate::compiler_triggers::attached_damage_received_life::tests::spiteful_shadows_oracle_compiles_and_renders_received_damage();
    crate::compiler_triggers::attached_damage_received_life::tests::received_damage_life_gain_uses_attached_damage_capture();
    crate::compiler_triggers::attached_damage_received_life::tests::received_damage_controller_damage_is_typed();
    crate::compiler_triggers::attached_damage_reflection::tests::guilty_conscience_oracle_compiles_and_renders_damage_reflection();
    crate::compiler_triggers::attached_damage_reflection::tests::attached_creature_damage_reflection_is_typed();
    attached_death_token::tests::generic_attached_artifact_aura_compiles_and_renders_both_triggers(
    );
    attached_end_step_damage::artifact_tests::your_end_step_damages_the_attached_artifacts_controller();
    entry_mill_aura::tests::aura_entry_mills_its_controllers_cards_and_renders_without_card_identity();
    entry_unattach_equipment::tests::aura_entry_unattaches_its_enchanted_equipment();
    entry_unattach_equipment::tests::generic_equipment_aura_compiles_and_renders();
}
