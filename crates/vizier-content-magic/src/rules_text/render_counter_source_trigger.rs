use super::{
    AbilityDefinition, CanonicalAbility, RulesTextBlock, RulesTextErrorKind, RulesTextRenderer,
};

impl RulesTextRenderer<'_> {
    fn render_source_counter_change(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        if ability.activation.is_some() {
            self.render_action(
                canonical,
                ability,
                super::super::misc_render::render_counter_change,
            )
        } else {
            self.render_action(
                canonical,
                ability,
                super::super::trigger_dynamic_render::render_counter_trigger,
            )
        }
    }

    pub(super) fn render_counter_and_source_trigger(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Option<Result<RulesTextBlock, RulesTextErrorKind>> {
        let rendered = match mechanic {
            "trigger.attached_damage_history_counter" => self.render_action(canonical, ability, super::super::trigger_dynamic_render::render_counter_trigger),
            "trigger.source_entry_attached_damage" | "trigger.upkeep_attached_damage" => self
                .render_action(
                    canonical,
                    ability,
                    super::super::trigger_render::render_attached_fixed_damage,
                ),
            "trigger.source_entry_controller_damage"
            | "trigger.source_entry_target_damage"
            | "trigger.source_event_target_damage"
            | "trigger.source_entry_each_opponent_damage" => self.render_action(
                canonical,
                ability,
                super::super::trigger_render::render_source_entry_damage,
            ),
            "trigger.source_tap_controller_and_creature_damage" => self.render_action(
                canonical,
                ability,
                super::super::trigger_render::render_source_tap_controller_and_creature_damage,
            ),

            "trigger.source_entry_other_creature_damage" => self.render_action(
                canonical, ability, super::super::entry_other_damage_render::render,
            ),
            "trigger.source_entry_energy_payment" => self.render_action(
                canonical, ability, super::super::entry_energy_payment_render::render,
            ),
            "trigger.source_entry_controller_energy" => self.render_action(
                canonical,
                ability,
                super::super::entry_energy_render::render,
            ),
            "trigger.heroic" | "trigger.cast_targeting_source" => self.render_action(
                canonical,
                ability,
                super::super::heroic_render::render,
            ),
            "trigger.cast_instant_sorcery_source_pump"
            | "trigger.cast_or_copy_instant_sorcery"
            | "trigger.magecraft" => self.render_action(
                canonical,
                ability,
                super::super::magecraft_render::render,
            ),
            "trigger.spell_cast_source_pump" => self.render_action(
                canonical,
                ability,
                super::super::magecraft_render::render_fixed_cast_pump,
            ),
            "trigger.landfall_land_entry_life" => self.render_action(
                canonical,
                ability,
                super::super::landfall_render::render_land_entry_life,
            ),
            "counter.seed_then_double_target" => self.render_action(
                canonical,
                ability,
                super::super::ordered_counter_doubling_render::render,
            ),
            "counter.double_source"
            | "trigger.landfall_double_source_counters"
            | "trigger.land_entry_double_source_counters" => self.render_action(
                canonical,
                ability,
                super::super::counter_doubling_render::render,
            ),
            "trigger.landfall_source_pump" | "trigger.land_entry_source_pump" => self.render_action(
                canonical,
                ability,
                super::super::landfall_render::render_land_entry_pump,
            ),
            "trigger.controlled_entry_counters" => self.render_action(canonical, ability, |catalog, face, ability| {
                super::super::controlled_entry_counter_render::render(catalog, face, ability, "")
            }),
            "trigger.departure_source_counters" => self.render_action(
                canonical,
                ability,
                super::super::departure_counter_render::render,
            ),
            "trigger.landfall_entry_counters" => self.render_action(canonical, ability, |catalog, face, ability| {
                super::super::controlled_entry_counter_render::render(catalog, face, ability, "Landfall — ")
            }),
            "trigger.alliance_entry_counters" => self.render_action(canonical, ability, |catalog, face, ability| {
                super::super::controlled_entry_counter_render::render(catalog, face, ability, "Alliance — ")
            }),
            "trigger.life_gain_source_counter" | "trigger.controller_sacrifice_source_counter" => self.render_action(
                canonical, ability, super::super::life_gain_counter_render::render,
            ),
            "trigger.second_draw_source_counter" => self.render_action(
                canonical, ability, super::super::second_draw_counter_render::render,
            ),
            "trigger.source_combat_damage_source_counter" => self.render_action(
                canonical, ability, super::super::source_combat_counter_render::render,
            ),
            "trigger.controlled_permanent_death_target_life_loss_source_power" => self.render_action(
                canonical, ability, super::super::controlled_death_source_power_render::render,
            ),
            "trigger.source_death_damage" => self.render_action(
                canonical,
                ability,
                super::super::trigger_source_death_damage_render::render,
            ),
            "trigger.source_entry_controller_life" | "trigger.source_departure_controller_life" => {
                self.render_source_life_change(canonical, ability)
            }
            "trigger.upkeep_controller_life_loss" => self.render_action(
                canonical,
                ability,
                super::super::trigger_upkeep_life_loss_render::render,
            ),
            "trigger.source_entry_adjust_existing_counters" => self.render_action(
                canonical,
                ability,
                super::super::counter_set_render::render_adjust_existing,
            ),
            "counter.change_target_bundle" => self.render_action(
                canonical, ability, super::super::target_counter_bundle_render::render,
            ),
            "counter.change_target" if ability.targets.len() == 2 => self.render_action(
                canonical,
                ability,
                super::super::target_counter_pair_render::render,
            ),
            "counter.source_change"
            | "counter.remove_paralyzation"
            | "counter.change_target"
            | "counter.source_bounded_resolution_choice" => self.render_action(
                canonical,
                ability,
                super::super::misc_render::render_counter_change,
            ),
            "counter.change_attached_object" if ability.activation.is_some() => self.render_source_counter_change(canonical, ability),
            "counter.change_attached_then_sacrifice_source_at_threshold" => self.render_action(
                canonical,
                ability,
                super::super::trigger_dynamic_render::render_attached_counter_threshold_trigger,
            ),
            "counter.change_source" => self.render_source_counter_change(canonical, ability),
            "counter.player_change" => self.render_action(
                canonical,
                ability,
                super::super::player_counter_render::render,
            ),
            "counter.change_source_by_combat_history" => self.render_action(
                canonical,
                ability,
                super::super::trigger_dynamic_render::render_conditional_source_counter_change,
            ),
            "counter.change_source_by_exiled_mana_value" => self.render_action(
                canonical,
                ability,
                super::super::misc_render::render_counter_change_by_exiled_mana_value,
            ),
            "counter.change_source_then_destroy_at_threshold" => self.render_action(
                canonical,
                ability,
                super::super::trigger_dynamic_render::render_counter_threshold_trigger,
            ),
            "trigger.draw_destroy_source" => self.render_action(
                canonical,
                ability,
                super::super::trigger_dynamic_render::render_draw_destroy_source,
            ),
            "counter.source_count_player_change" => self.render_action(
                canonical,
                ability,
                super::super::trigger_dynamic_render::render_player_set_counter_change,
            ),
            "counter.source_count_damage_to_controller" => self.render_action(
                canonical,
                ability,
                super::super::source_counter_render::render_end_step_source_destroy_and_counter_damage,
            ),
            "trigger.optional_source_color" => self.render_action(
                canonical,
                ability,
                super::super::trigger_dynamic_render::render_optional_source_color,
            ),
            "trigger.permanent_count_parity_effects" => self.render_action(
                canonical,
                ability,
                super::super::trigger_dynamic_render::render_permanent_count_parity,
            ),
            "trigger.upkeep_even_permanent_count_control_change" => self.render_action(
                canonical,
                ability,
                super::super::controller_render::render_even_count_control_change,
            ),
            "counter.sleight_color_choice" => self.render_action(
                canonical,
                ability,
                super::super::misc_render::render_source_color_choice,
            ),
            "trigger.resolution_staged_counter_payment" => self.render_action(
                canonical,
                ability,
                super::super::trigger_dynamic_render::render_staged_counter_payment,
            ),
            "trigger.resolution_sacrifice_four_unless" => self.render_action(
                canonical,
                ability,
                super::super::trigger_contract_render::render_entry_unless_creatures_sacrificed,
            ),
            "trigger.upkeep_destroy_unless_sacrifice_basic_lands" => self.render_action(
                canonical,
                ability,
                super::super::trigger_contract_render::render_upkeep_destroy_unless_sacrifices,
            ),
            _ => return None,
        };
        Some(rendered)
    }
}
