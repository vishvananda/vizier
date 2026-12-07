impl RulesTextRenderer<'_> {
    pub(in crate::rules_text) fn render_extended_counter_ability(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        if is_trigger_contract_mechanic(mechanic) {
            return self.render_trigger_contract(canonical, ability, mechanic);
        }
        if let Some(rendered) = self.render_counter_and_source_trigger(canonical, ability, mechanic)
        {
            return rendered;
        }
        match mechanic {
            "trigger.combat_delayed_source_sacrifice_damage" => self.render_action(
                canonical,
                ability,
                super::schedule_trigger_render::render_source_combat_sacrifice_damage,
            ),
            "trigger.combat_delayed_destroy_counter" => self.render_action(
                canonical,
                ability,
                super::schedule_trigger_render::render_enchanted_combat_delayed_destroy_counter,
            ),
            "counter.change_attached_object"
            | "trigger.permanent_tap_wind_counter"
            | "trigger.attached_tap_minus_zero_minus_two_counter"
            | "trigger.cast_subtype_optional_counter"
            | "trigger.spell_cast_source_counter"
            | "trigger.combat_participation_counter_change"
            | "trigger.controller_damage_source_counters"
            | "trigger.damage_history_counter_source"
            | "trigger.end_step_source_damage_counter"
            | "trigger.damage_recipient_counter_source"
            | "trigger.source_damages_player_counter"
            | "trigger.death_history_source_counters" => self.render_action(
                canonical,
                ability,
                super::trigger_dynamic_render::render_counter_trigger,
            ),
            "trigger.attacker_unblocked_defending_poison" => self.render_action(
                canonical,
                ability,
                super::trigger_unblocked_poison_render::render,
            ),
            "choice.object_integer" => self.render_action(
                canonical,
                ability,
                super::trigger_dynamic_render::render_stored_integer_choice,
            ),
            "trigger.combat_block_delayed_destroy"
            | "trigger.combat_damage_graveyard_count_life_loss"
            | "trigger.combat_relation_regeneration_prohibition"
            | "trigger.source_zone_change_object_set_tap"
            | "trigger.resolution_variable_mana_payment"
            | "trigger.upkeep_select_permanents_pay_per_selected"
            | "turn.upkeep_selection_payment"
            | "trigger.resolution_sacrifice_choice"
            | "trigger.life_loss_sacrifice_unless_discard"
            | "trigger.creature_death_controller_sacrifice_land"
            | "trigger.enters_sacrifice_creature"
            | "trigger.resolution_sacrifice_land"
            | "trigger.resolution_counter_observed_spell"
            | "trigger.resolution_active_player_sacrifice_permanent"
            | "trigger.resolution_basic_land_sacrifice_untap"
            | "trigger.resolution_optional_sacrifice_or_effect"
            | "trigger.resolution_sacrifice_object_condition"
            | "trigger.upkeep_sacrifice_set_or_opponent_control"
            | "trigger.resolution_payment_then_opponent_choice"
            | "trigger.persistent_marked_land_counter_cleanup"
            | "trigger.land_subtype_mana_ability"
            | "trigger.global_land_mana_ability"
            | "trigger.end_step_intervening_condition"
            | "trigger.end_step_source_controller_did_not_attack_sacrifice"
            | "trigger.end_step_composed_source_condition"
            | "trigger.end_step_attached_object_attack_condition"
            | "trigger.damage_opponent_random_discard"
            | "damage.prevention.combat_to_and_by_source"
            | "trigger.zone_change_return_to_owner_hand"
            | "trigger.attacker_unblocked_optional_damage"
            | "trigger.unblocked_sacrifice_destroy"
            | "trigger.unblocked_sacrifice_discard"
            | "trigger.damage_player_chosen_discard"
            | "trigger.damage_history_end_step_return_control_loss"
            | "trigger.attached_land_mana_ability"
            | "trigger.attached_intervening_keyword_damage_removal"
            | "trigger.attached_controller_resolution_payment_life"
            | "trigger.source_combat_role_pump_by_count"
            | "continuous.source_combat_role_pump_by_subtype_count"
            | "continuous.source_power_toughness_until_end_of_turn"
            | "continuous.other_combat_role_pump_by_count"
            | "damage.result_conditional_source_tap"
            | "damage.result_conditional_source_tap_sacrifice"
            | "permanent.attached_untap"
            | "permanent.attached_untap_activation_limit"
            | "phasing.until_source_leaves" => {
                self.render_trigger_contract(canonical, ability, mechanic)
            }
            "cost.sacrifice_permanent_and_mana.add_mana_value"
            | "cost.object_mana_value_combination"
            | "copy.upkeep_recopy_with_exceptions"
            | "continuous.change_characteristics"
            | "continuous.change_card_types"
            | "continuous.temporary_self_animation"
            | "continuous.grant_keyword_and_delayed_destroy"
            | "continuous.grant_keyword_and_delayed_sacrifice"
            | "continuous.target_pump_keyword_and_mutual_sacrifice"
            | "continuous.grant_keyword_and_delayed_source_destroy_on_target_death"
            | "continuous.grant_keyword_and_delayed_target_destroy_on_source_leaves"
            | "continuous.target_pump_and_delayed_sacrifice"
            | "continuous.target_pump_and_delayed_source_sacrifice"
            | "damage.source_damage_recovery_prohibition"
            | "continuous.basic_land_type_while_source"
            | "continuous.basic_land_type_until_controller_untap"
            | "continuous.basic_land_type_while_countered"
            | "continuous.basic_land_type_permanent"
            | "continuous.supertype"
            | "continuous.object_set_animation"
            | "continuous.crew"
            | "counter.record_mana_kind"
            | "mana.add_last_noted_kind"
            | "combat.cant_be_blocked_until_end_of_turn"
            | "combat.cant_be_blocked_by_walls_until_end_of_turn"
            | "destruction.cant_be_regenerated_until_end_of_turn"
            | "ante.each_player"
            | "ante.each_player_may_top_card_set_life"
            | "ante.contract"
            | "ante.target_may_ante_or_flip"
            | "continuous.target_toughness_conditional_pump_eot"
            | "zone.ordered_graveyard_optional_return"
            | "zone.reanimate_attached_creature_card"
            | "zone.reanimate_attached_creature_card_tapped"
            | "zone.sacrifice_linked_animated_creature"
            | "continuous.grant_flying_and_delayed_random_sacrifice" => {
                self.render_complex(canonical, ability, mechanic)
            }
            "combat.blocked_count_pump" => self.render_blocked_count_pump(canonical, ability),
            "casting.flash_until_end_of_turn" => {
                self.render_action(canonical, ability, super::ordered_render::render_cast_flash)
            }
            "effects.ordered"
            | "trigger.delayed_spell_cast_counter"
            | "zone.choose_target_player_hand_cards_in_chosen_order"
            | "zone.repeated_opponent_graveyard_choice_optional_payment"
            | "damage.targeted_and_schedule_source_destroy"
            | "damage.prevention.target_and_schedule_source_owner_hand"
            | "damage.prevention.combat_to_and_by_target" => {
                self.render_ordered(canonical, ability)
            }
            "damage.targeted_and_regeneration_prohibition" => self.render_action(
                canonical,
                ability,
                super::ordered_render::render_damage_and_regeneration_prohibition,
            ),
            "damage.prevention.combat_by_target" => self.render_action(
                canonical,
                ability,
                super::ordered_render::render_source_combat_damage_prevention,
            ),
            "damage.combat_target_payment" => self.render_action(
                canonical,
                ability,
                super::ordered_render::render_combat_target_payment,
            ),
            "combat.attacking_without_flying_payment" => {
                self.render_action(canonical, ability, super::combat_payment_render::render)
            }
            "trigger.chosen_player_dynamic_hand_damage"
            | "trigger.chosen_player_dynamic_hand_change"
            | "trigger.upkeep_ability_controller_dynamic_hand_change"
            | "trigger.damage_amount_controller_life"
            | "trigger.upkeep_active_player_dynamic_damage"
            | "trigger.upkeep_active_player_locked_damage"
            | "trigger.attached_zone_departure_dynamic_damage"
            | "trigger.source_death_owner_life_loss"
            | "trigger.damage_amount_source_controller_damage"
            | "combat.attackers_declared_object_set_destroy"
            | "trigger.end_step_untapped_creatures_destroy" => self.render_action(
                canonical,
                ability,
                super::trigger_dynamic_render::render_dynamic_trigger,
            ),
            "trigger.upkeep_active_player_snow_land_damage" => self.render_action(
                canonical,
                ability,
                super::trigger_snow_render::render_upkeep_snow_land_damage,
            ),
            "trigger.mana_conditional_snow_bonus" => self.render_action(
                canonical,
                ability,
                super::trigger_snow_render::render_island_mana_conditional_snow_bonus,
            ),
            "trigger.upkeep_source_historical_damage" => {
                self.render_historical_damage(canonical, ability)
            }
            _ => self.render_registered_contract(canonical, ability, mechanic),
        }
    }
}
