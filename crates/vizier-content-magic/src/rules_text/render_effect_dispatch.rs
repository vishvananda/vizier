use super::super::modifier_tap_render;
use super::{
    CanonicalAbility, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextRenderer,
    RulesTextToken,
};
use crate::AbilityDefinition;

impl RulesTextRenderer<'_> {
    fn render_venture(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let mut block =
            self.render_action(canonical, ability, super::super::venture_render::render)?;
        if self.reminder_policy == super::super::ReminderPolicy::Standard {
            block.tokens.push(super::super::RulesTextToken::Text(
                " (Enter the first room or advance to the next room.)".to_owned(),
            ));
        }
        Ok(block)
    }

    /// The entry sentence, with the ability that it quotes.
    fn render_kicked_entry(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        let (mut tokens, quoted) =
            super::super::kicked_entry_render::render(self.catalog, face, ability)?;
        if let Some(ordinal) = quoted {
            let invalid = || RulesTextErrorKind::InvalidProgramShape("kicked entry grant");
            let granted = self
                .catalog
                .ability_on_owner(ability.owner, ordinal)
                .and_then(|id| self.catalog.ability(id))
                .ok_or_else(invalid)?;
            let Some(RulesTextToken::Text(last)) = tokens.last_mut() else {
                return Err(invalid());
            };
            *last = last.strip_suffix('.').ok_or_else(invalid)?.to_owned() + " and with \"";
            tokens.extend(self.render_ability(granted)?.tokens);
            tokens.push(RulesTextToken::Text("\"".to_owned()));
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens,
        })
    }

    fn render_specialized_effect(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Option<Result<RulesTextBlock, RulesTextErrorKind>> {
        if mechanic.starts_with("paradox.") || mechanic.starts_with("cast_origin.") {
            return Some(self.render_action(
                canonical,
                ability,
                super::super::paradox_render::render,
            ));
        }
        if mechanic.starts_with("radiance.") || mechanic.starts_with("shared_color.") {
            return Some(self.render_action(
                canonical,
                ability,
                super::super::radiance_render::render,
            ));
        }
        if mechanic == "venture-into-the-dungeon" {
            return Some(self.render_venture(canonical, ability));
        }
        match mechanic {
            "replacement.kicked_entry" => {
                return Some(self.render_kicked_entry(canonical, ability));
            }
            "trigger.face_up_choose_color_turn_lived_mana" => {
                return Some(self.render_action(
                    canonical,
                    ability,
                    super::super::trigger_render::render_face_up_turn_lived_mana,
                ));
            }
            "trigger.alternative_cast_entry_payoff" => {
                return Some(self.render_action(
                    canonical,
                    ability,
                    super::super::web_slinging_render::entry,
                ));
            }
            "mana.target_counter_cost_convert" => {
                return Some(self.render_action(
                    canonical,
                    ability,
                    super::super::counter_mana_convert_render::render,
                ));
            }
            "draw.controller_numeric" | "draw.controlled_colored_creatures" => {
                return Some(self.render_draw(canonical, ability, false));
            }
            "draw.targeted_numeric" => return Some(self.render_draw(canonical, ability, true)),
            _ => {}
        }
        if let Some(renderer) = additional_renderer(mechanic) {
            return Some(self.render_action(canonical, ability, renderer));
        }
        let renderer = match mechanic {
            "continuous.target_modifier_then_set_tapped" => modifier_tap_render::target,
            "continuous.untap_then_target_modifier" => modifier_tap_render::untap_then_modifier,
            "continuous.target_modifier_then_set_that_creature_tapped" => {
                modifier_tap_render::that_creature
            }
            "continuous.controlled_modifier_then_untap" => modifier_tap_render::controlled,
            "continuous.controlled_modifier_then_untap_those_creatures" => {
                modifier_tap_render::those_creatures
            }
            "combat.destroy_nonwall_blockers_of_attached_creature" => {
                super::super::attached_blocker_destruction_render::render
            }
            "explore.target" => super::super::explore_target_render::render,
            "parley" | "card_flow.counted_top_reveal" => super::super::parley_render::render,
            "voting.councils_dilemma" => super::super::voting_per_ballot_render::render,
            "continuous.chosen_creature_type" => super::super::chosen_creature_type_render::render,
            "voting.will_of_the_council" => super::super::voting_render::render,
            "library.bounded_subtype_to_battlefield" => {
                super::super::bounded_library_search_render::render
            }
            "library.activated_basic_land_to_battlefield" => {
                super::super::library_search_render::render_activated_basic_land
            }
            "library.shuffle" => super::super::library_search_render::render_shuffle,
            "library.move_inspected_card" => super::super::inspected_library_move_render::render,
            "library.selected_effects" => super::super::library_selected_effects_render::render,
            "trigger.controlled_subtype_entry_optional_transform" => {
                super::super::transform_render::controlled_entry
            }
            "trigger.upkeep_previous_turn_spells_transform" => {
                super::super::upkeep_transform_render::render
            }
            "trigger.damage_recipient_ability_word" | "trigger.damage_recipient_effects" => {
                super::super::damage_recipient_render::render
            }
            "trigger.opus" | "trigger.cast_payment" => super::super::opus_render::render,
            "trigger.repartee" | "trigger.cast_targeting_permanent" => {
                super::super::repartee_render::render
            }
            "trigger.raid" => super::super::raid_render::render,
            "revolt.trigger"
            | "revolt.entry_counters"
            | "disappear.trigger"
            | "disappear.entry_counters"
            | "departure_history.trigger"
            | "departure_history.entry_counters" => super::super::revolt_render::render,
            "trigger.subtype_entry_ability_word" | "trigger.source_or_subtype_entry" => {
                super::super::rally_render::render
            }
            "card_flow.source_entry_optional_discard_draw" => {
                super::super::entry_discard_draw_render::render
            }
            "card_flow.discard_then_draw_if_discarded" => {
                super::super::discard_followup_render::render
            }
            "card_flow.bound_converge_draw_life" => super::super::draw_life_render::render_converge,
            "player_effect.ordered_counts" => super::super::object_count_render::render_ordered,
            "card_flow.fixed_draw_then_lose_life" => super::super::fixed_draw_life_render::render,
            "card_flow.bound_draw_life" => super::super::draw_life_render::render,
            "card_flow.draw_and_lose_life_equal_to_speed" => super::super::speed_render::render,
            "combat.require_attack_at_player" => super::super::attack_player_render::render,
            "combat.random_opponent_directed_attack" => {
                super::super::attack_player_render::random_opponent
            }
            "counter.random_missing_source_kind" => {
                super::super::random_missing_counter_render::render
            }
            "trigger.bargain_entry" => super::super::bargain_render::entry,
            "trigger.tribute_entry" => super::super::tribute_render::entry,
            "trigger.source_enters_destroy_target" => super::super::entry_destroy_render::render,
            "zone.source_enters_return_spell_card" => {
                super::super::entry_spell_return_render::render
            }
            "trigger.source_enters_optional_basic_land_search" => {
                super::super::entry_search_render::render
            }
            "trigger.source_entry_keyword" => super::super::entry_instruction_render::render,
            "trigger.kicker_entry_draw" => super::kicker_render::entry_draw,
            "trigger.kicker_entry_life" => super::kicker_render::entry_life,
            "trigger.multikicker_entry_life" => super::multikicker_render::entry_life,
            "trigger.kicker_entry_destroy_land" => super::kicker_render::entry_destroy_land,
            "spell.kicker_draw_instead" => super::kicker_render::spell_draw_instead,
            "counter.change_target_on_entry" => super::super::entry_target_counter_render::render,
            "counter.source_attacks_toughness_bound" => {
                super::super::young_hero_role_render::render
            }
            "attachment.reconfigure_attach" | "attachment.reconfigure_detach" => {
                super::super::reconfigure_render::render
            }
            "attachment.source_enters_attach_target_creature_you_control" => {
                super::super::enters_attach_equipment_render::render
            }
            "modify.creature_set_power_toughness_entry_eot"
            | "modify.creature_set_power_toughness_entry_keyword_eot" => {
                super::super::enters_pump_set_render::render
            }
            "modify.target_power_toughness_entry_eot" => {
                super::super::enters_pump_target_render::render
            }
            "modify.target_characteristics_entry_keyword_eot" => {
                super::super::enters_pump_target_render::render_keyword
            }
            "modify.target_characteristics_attack_keyword_eot" => {
                super::super::enters_pump_target_render::render_attack_keyword
            }
            "continuous.remove_banding_abilities" => {
                super::super::continuous_render::render_remove_banding_abilities
            }
            "layout.flip" | "layout.flip_keyword_state" | "layout.flip_life_state" => {
                super::super::flip_render::render
            }
            "layout.transform" => super::super::transform_render::render,
            "object.source_attacks_create_attacking_tokens" => {
                super::super::source_attack_tokens_render::render
            }
            "layout.meld" => super::super::meld_render::render,
            "trigger.controlled_token_damage_draw"
            | "trigger.controlled_token_damage_exile"
            | "trigger.controlled_token_damage_copy_cast_convert" => {
                super::super::token_damage_render::render
            }
            "layout.convert.parity_token" => super::super::convert_trigger_render::render,
            "layout.convert" => super::super::transform_render::render_convert,
            "combat.target_cant_attack" => super::super::target_rule_render::render,
            "zone.source_spell_cast_optional_return" => {
                super::super::source_spell_return_render::render
            }
            "card_flow.source_graveyard_discard_draw" => {
                super::super::source_entry_return_render::render_discard_draw
            }
            "zone.source_entry_optional_bounded_return" => {
                super::super::source_entry_return_render::render
            }
            "zone.exile_top_cards_for_play" => super::super::exile_play_render::render,
            "life.group_loss" => super::super::group_life_loss_render::render,
            "life.source_entry_group_loss" => {
                super::super::group_life_loss_render::render_source_entry
            }
            "life.controller_upkeep_group_loss" => {
                super::super::group_life_loss_render::render_controller_upkeep
            }
            "life.exchange_with_target" => super::super::life_exchange_render::render,
            "detain.target" => super::super::detain_render::render,
            "combat.goad_target_creature" => super::super::goad_render::render_target,
            "combat.goad_all_other_creatures" => super::super::goad_render::render_other_creatures,
            "combat.goad_and_restrict_blocks" => {
                super::super::goad_render::render_goad_and_restrict_blocks
            }
            "object.suspect" => super::super::suspect_render::render,
            "object.unsuspect.source_enters" => {
                super::super::suspect_render::render_entry_clearance
            }
            "object.suspect.source_dies" => super::super::suspect_render::render_death,
            "object.suspect.source_dies_reminder" => {
                super::super::suspect_render::render_death_with_reminder
            }
            "object.monstrosity" | "object.monstrosity.reminder" => {
                super::super::monstrosity_render::render
            }
            "exert.attack_draw" => super::super::exert_render::draw,
            "exert.object" => super::super::exert_render::action,
            "prepare.object" => super::super::prepared_render::render,
            "combat.participants_protection" => super::super::combat_protection_render::render,
            "combat.unblocked_optional_damage_prevention"
            | "combat.attached_unblocked_optional_power_damage_prevention" => {
                super::super::unblocked_optional_damage_render::render
            }
            "trigger.resolution_optional_counter_or_damage" => {
                super::super::land_counter_choice_render::render
            }
            "trigger.resolution_optional_counter_or_damage_they" => {
                super::super::land_counter_choice_render::render_they
            }
            "library.search_basic_land_to_battlefield_staged" => {
                super::super::library_search_staged_render::render
            }
            "library.search_basic_land_to_battlefield_staged_that_card" => {
                super::super::library_search_staged_render::render_that_card
            }
            "permanent.tap_object_set" => super::super::tap_opponents_render::render,
            "modal.commander_both"
            | "modal.entwine"
            | "modal.escalate"
            | "trigger.source_entry_modal"
            | "trigger.step_modal"
            | "modal.choose_one"
            | "modal.choose_up_to_one"
            | "modal.choose_one_or_both"
            | "modal.spree"
            | "modal.tiered"
            | "modal.choose_one_or_more"
            | "modal.choose_two"
            | "modal.choose_three_repeated"
            | "modal.choose_three"
            | "modal.source_entry_or_attack" => {
                if self.reminder_policy == super::super::ReminderPolicy::Standard {
                    super::super::one_or_both_render::render_with_reminders
                } else {
                    super::super::one_or_both_render::render
                }
            }
            "object.populate" | "object.populate.reminder" => super::super::populate_render::render,
            "draw.reveal_then_may_cast" => super::super::exile_play_render::render_draw_cast,
            "resource.payment" => super::super::unless_resource_render::render,
            "zone.exile_target_permanent_type" | "zone.exile_target_graveyard_card" => {
                super::super::one_or_both_render::render_single_exile
            }
            "zone.exile_fixed_target" => super::super::one_or_both_render::render_fixed_exile,
            _ => return None,
        };
        Some(self.render_action(canonical, ability, renderer))
    }

    fn render_effect_prefix(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Option<Result<RulesTextBlock, RulesTextErrorKind>> {
        if let Some(rendered) = self.render_prowl(canonical, ability, mechanic) {
            return Some(rendered);
        }
        if mechanic == "destroy.permanent_guard" {
            return Some(self.render_action(
                canonical,
                ability,
                super::super::permanent_guard_render::render,
            ));
        }
        if matches!(mechanic, "fateful_hour.spell" | "controller_life.spell") {
            return Some(self.render_action(
                canonical,
                ability,
                super::super::fateful_hour_render::render,
            ));
        }
        if mechanic == "airbend" {
            return Some(self.render_action(
                canonical,
                ability,
                super::super::airbend_render::render,
            ));
        }
        if matches!(
            mechanic,
            "earthbend" | "earthbend.reminder" | "earthbend.sequence_reminder"
        ) {
            return Some(self.render_action(
                canonical,
                ability,
                super::super::earthbend_render::render,
            ));
        }
        self.render_ordered_card_choice(canonical, ability, mechanic)
            .or_else(|| self.render_counter_effect_body(canonical, ability, mechanic))
            .or_else(|| self.render_attachment_mana_and_fem_body(canonical, ability, mechanic))
            .or_else(|| self.render_specialized_effect(canonical, ability, mechanic))
    }

    pub(super) fn render_pump(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        Ok(RulesTextBlock {
            source: super::super::RulesTextBlockSource::Ability(canonical.id),
            tokens: super::super::action_render::render_pump(self.catalog, face, ability)?,
        })
    }

    pub(super) fn render_pump_and_no_defender(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        Ok(RulesTextBlock {
            source: super::super::RulesTextBlockSource::Ability(canonical.id),
            tokens: super::super::action_render::render_pump_and_no_defender(
                self.catalog,
                face,
                ability,
            )?,
        })
    }

    pub(super) fn render_spell_cast_trigger(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let renderer = match mechanic {
            "layout.class_level" | "layout.class_level_trigger" | "trigger.draw_card" => {
                super::super::class_render::render
            }
            "trigger.spell_cast_may_pay_chosen_discard" => {
                super::super::trigger_render::render_spell_cast_optional_chosen_discard
            }
            "trigger.spell_cast_may_draw_unless_paid" => {
                super::super::trigger_render::render_spell_cast_may_draw_unless_paid
            }
            _ => super::super::trigger_render::render_spell_cast_optional_draw,
        };
        self.render_action(canonical, ability, renderer)
    }

    pub(super) fn render_effect_body(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        if let Some(rendered) = self.render_effect_prefix(canonical, ability, mechanic) {
            return rendered;
        }
        if let Some(rendered) = self.render_zone_and_tap_body(canonical, ability, mechanic) {
            return rendered;
        }
        match mechanic {
            "tap.target_creatures_damage_flying" => self.render_action(
                canonical,
                ability,
                super::super::tap_damage_render::render_tap_targets_then_damage_flying,
            ),
            "permanent.untap_object_set" => self.render_action(
                canonical,
                ability,
                super::super::action_render::render_untap_color_creatures,
            ),
            "permanent.tap_color_creatures" => self.render_action(
                canonical,
                ability,
                super::super::tap_render::render_color_creatures,
            ),
            "zone.destroy_all" | "zone.destroy_all_without_regeneration" => {
                self.render_destroy_all(canonical, ability)
            }
            "zone.move_two_targets_owner_hand" => self.render_two_target_return(canonical, ability),
            "zone.move_bounded_targets_owner_hand" => self.render_action(
                canonical,
                ability,
                super::super::two_target_return_render::render_bounded,
            ),
            "trigger.source_enters_mill_all_then_even_creature"
            | "zone.mill_all_then_return_even_creature" => self.render_action(
                canonical,
                ability,
                super::super::zone_render::render_entry_mill_all_then_even_creature,
            ),
            "trigger.source_enters_target_player_mill" => self.render_action(
                canonical,
                ability,
                super::super::zone_render::render_entry_mill_target_player,
            ),
            "zone.mill_controller" => self.render_action(
                canonical,
                ability,
                super::super::zone_render::render_activated_controller_mill,
            ),
            "zone.mill_target_player" => self.render_action(
                canonical,
                ability,
                super::super::zone_render::render_mill_target_player,
            ),
            "zone.destroy_then_mana_value_life" => self.render_action(
                canonical,
                ability,
                super::super::zone_render::render_destroy_then_mana_value_life,
            ),
            "zone.destroy_then_gain_life" => self.render_action(
                canonical,
                ability,
                super::super::zone_render::render_destroy_then_gain_life,
            ),
            "zone.bound_object_results" => self.render_action(
                canonical,
                ability,
                super::super::object_count_render::render_movement_results,
            ),
            "zone.destroy_then_target_controller_loss" => self.render_action(
                canonical,
                ability,
                super::super::zone_render::render_destroy_then_target_controller_loss,
            ),
            "zone.destroy_then_damage_target_controller" => self.render_action(
                canonical,
                ability,
                super::super::zone_render::render_destroy_then_damage_target_controller,
            ),
            "zone.exile_two_nonartifact_creatures_damage_controller" => self.render_action(
                canonical,
                ability,
                super::super::ordered_render::render_two_target_exile_damage,
            ),
            "zone.move_owned_object_set" => self.render_action(
                canonical,
                ability,
                super::super::zone_render::render_move_owned_object_set,
            ),
            "zone.exile_graveyard" => self.render_action(
                canonical,
                ability,
                super::super::zone_render::render_exile_target_player_graveyard,
            ),
            "zone.exile_object_set_controller_draw" => self.render_action(
                canonical,
                ability,
                super::super::hand_zone_render::render_exile_object_set_controller_draw,
            ),
            "zone.exile_target_set" => self.render_action(
                canonical,
                ability,
                super::super::target_exile_render::render,
            ),
            "zone.conditional_source_move_then_effects"
            | "zone.resolution_payment_ownership_exchange"
            | "zone.optional_hand_card_to_battlefield" => self.render_action(
                canonical,
                ability,
                super::super::resolution_movement_render::render,
            ),
            "zone.object_set_to_owner_graveyard_as_sacrifice" => {
                self.render_action(canonical, ability, super::super::expansion_render::render)
            }
            "continuous.set_color" => self.render_set_color(canonical, ability),
            "continuous.target_color_choice" => self.render_action(
                canonical,
                ability,
                super::super::misc_render_leg::render_target_color_choice,
            ),
            "continuous.grant_ability" => self.render_granted_ability(canonical, ability),
            "continuous.grant_keyword" | "continuous.grant_keyword_until_end_of_turn" => {
                self.render_grant_keyword(canonical, ability)
            }
            "continuous.target_keyword_pair_until_end_of_turn" => self.render_action(
                canonical,
                ability,
                super::super::continuous_render::render_grant_keyword_pair,
            ),
            "continuous.remove_keyword_until_end_of_turn" => self.render_action(
                canonical,
                ability,
                super::super::continuous_render::render_remove_keyword,
            ),
            "continuous.source_remove_defender" => self.render_action(
                canonical,
                ability,
                super::super::combat_restriction_render::render_source_blocks_remove_defender,
            ),
            "continuous.pump_and_grant_keyword_until_end_of_turn" => self.render_action(
                canonical,
                ability,
                super::super::continuous_render::render_pump_and_grant_keyword,
            ),
            "activated.public_object_choice" => self.render_action(
                canonical,
                ability,
                super::super::trigger_public_object_move::render_activated,
            ),
            "stack.counter_then_public_choice" | "zone.return_then_public_choice" => self
                .render_action(
                    canonical,
                    ability,
                    super::super::trigger_public_object_move::render_after_targeted_effect,
                ),
            "stack.counter"
            | "stack.counter_target"
            | "stack.counter_target_activated_ability"
            | "stack.counter_target_spell_targeting_source_controller_permanent" => self
                .render_action(
                    canonical,
                    ability,
                    super::super::action_render::render_counter,
                ),
            "turn.grant_extra" => self.render_action(
                canonical,
                ability,
                super::super::action_render::render_extra_turn,
            ),
            "discard.targeted_random" => self.render_action(
                canonical,
                ability,
                super::super::action_render::render_random_discard,
            ),
            "discard.targeted_chosen" => self.render_action(
                canonical,
                ability,
                super::super::action_render::render_chosen_discard,
            ),
            "discard.targeted_random_creature" => self.render_action(
                canonical,
                ability,
                super::super::action_render::render_random_creature_discard,
            ),
            "discard.targeted_random_hand_card_conditional_life" => self.render_action(
                canonical,
                ability,
                super::super::action_render::render_random_hand_conditional_life,
            ),
            "discard.targeted_reveal_nonlands" => self.render_action(
                canonical,
                ability,
                super::super::hand_zone_render::render_reveal_and_discard_nonlands,
            ),
            "knowledge.inspect_target_object" => self.render_action(
                canonical,
                ability,
                super::super::private_inspection_render::object,
            ),
            "knowledge.inspect_hand" => self.render_action(
                canonical,
                ability,
                super::super::private_inspection_render::hand,
            ),
            "knowledge.inspect_random_hand_card" => self.render_action(
                canonical,
                ability,
                super::super::action_render::render_inspect_random_hand,
            ),
            "continuous.pump_until_end_of_turn_and_controller_damage" => self.render_action(
                canonical,
                ability,
                super::super::action_render::render_self_pump_and_controller_damage,
            ),
            "continuous.grant_keyword_until_end_of_turn_and_controller_damage" => self
                .render_action(
                    canonical,
                    ability,
                    super::super::action_render::render_self_keyword_and_controller_damage,
                ),
            "continuous.pump_and_ignore_defender_until_end_of_turn" => {
                self.render_pump_and_no_defender(canonical, ability)
            }
            "continuous.ignore_defender_until_end_of_turn" => self.render_action(
                canonical,
                ability,
                super::super::continuous_render::render_no_defender,
            ),
            "continuous.target_power_toughness_and_keyword_until_end_of_turn"
            | "modify.source_power_toughness_becomes_blocked_eot"
            | "modify.source_power_toughness_blocks_eot"
            | "modify.source_power_toughness_combat_block_eot"
            | "modify.source_power_toughness_combat_attack_eot"
            | "modify.source_power_toughness_combat_unblocked_eoc"
            | "modify.source_power_toughness_turn_unblocked"
            | "continuous.object_set_power_toughness_until_end_of_turn"
            | "continuous.object_set_pump_pair_until_end_of_turn" => {
                self.render_continuous_pump(canonical, ability, mechanic)
            }
            "continuous.set_base_power_toughness_until_end_of_turn"
            | "continuous.set_base_power_until_end_of_turn" => self.render_action(
                canonical,
                ability,
                super::super::action_render::render_set_base_power_toughness,
            ),
            "continuous.set_base_toughness_to_target_power" => self.render_action(
                canonical,
                ability,
                super::super::target_power_render::render_set_base_toughness_to_target_power,
            ),
            _ => self.render_damage_and_outcome_body(canonical, ability, mechanic),
        }
    }

    fn render_zone_and_tap_body(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Option<Result<RulesTextBlock, RulesTextErrorKind>> {
        match mechanic {
            "continuous.pump_until_end_of_turn"
            | "continuous.counted_pump"
            | "modify.power_toughness_eot"
            | "continuous.attached_pump_choice_until_end_of_turn" => {
                Some(self.render_pump(canonical, ability))
            }
            "zone.move" => Some(self.render_zone_move(canonical, ability)),
            "zone.exile_attached_object" => Some(self.render_action(
                canonical,
                ability,
                super::super::aura_action_render::render_exile_attached,
            )),
            "zone.return_attached_creature_and_source_aura" => Some(self.render_action(
                canonical,
                ability,
                super::super::aura_return_render::render_attached_creature_and_source_return,
            )),
            "zone.return_attached_creature_to_owner_hand" => Some(self.render_action(
                canonical,
                ability,
                super::super::aura_return_render::render_attached_creature_return,
            )),
            "zone.destroy_source" => Some(self.render_action(
                canonical,
                ability,
                super::super::aura_action_render::render_destroy_source,
            )),
            "zone.destroy" => Some(self.render_destroy(canonical, ability, true)),
            "zone.destroy_without_regeneration" => {
                Some(self.render_destroy(canonical, ability, false))
            }
            "zone.destroy_unless_life_toughness" => Some(self.render_action(
                canonical,
                ability,
                super::super::action_render::render_destroy_unless_controller_pays_life,
            )),
            "cost.pay_life" => Some(self.render_action(
                canonical,
                ability,
                super::super::action_render::render_additional_pay_life_destruction,
            )),
            "replacement.regeneration" | "replacement.regeneration_counter_cost" => {
                Some(self.render_regenerate(canonical, ability))
            }
            "replacement.regeneration_shield_rider" => Some(self.render_action(
                canonical,
                ability,
                super::super::action_render::render_regeneration_rider,
            )),
            "continuous.source_shroud_and_untap_restriction" => {
                Some(self.render_action(canonical, ability, super::source_shroud_render::render))
            }
            "continuous.source_shroud_and_untap_restriction_explicit_source" => {
                Some(self.render_action(
                    canonical,
                    ability,
                    super::source_shroud_render::render_explicit_source,
                ))
            }
            "permanent.set_tapped" => Some(self.render_set_tapped(canonical, ability)),
            "permanent.tap_targets_then_draw_inline" => Some(self.render_action(
                canonical,
                ability,
                super::super::tap_draw_render::render_inline,
            )),
            "permanent.tap_targets_then_draw" => {
                Some(self.render_action(canonical, ability, super::super::tap_draw_render::render))
            }
            _ => None,
        }
    }

    fn render_attachment_mana_and_fem_body(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Option<Result<RulesTextBlock, RulesTextErrorKind>> {
        match mechanic {
            "combat.delayed_targeted_unblocked_counter" => Some(self.render_action(
                canonical,
                ability,
                super::super::action_render::render_delayed_unblocked_counter,
            )),
            "choice.tap_white_creatures_choose_plains_destroy_unchosen" => {
                Some(self.render_action(
                    canonical,
                    ability,
                    super::super::action_render::render_coordinated_land_selection,
                ))
            }
            "attachment.aura" | "attachment.aura_graveyard_card" => {
                Some(self.render_aura(canonical, ability))
            }
            "mana.add_fixed_or_chosen_color" => Some(self.render_action(
                canonical,
                ability,
                super::super::mana_chosen_color_choice_render::render,
            )),
            "mana.add_chosen_color" => Some(self.render_action(
                canonical,
                ability,
                super::super::mana_chosen_color_render::render,
            )),
            "mana.add_one"
            | "mana.add_counted"
            | "mana.add_one_color_choice"
            | "mana.add_one_color_choice_and_schedule_control"
            | "mana.and_next_untap"
            | "mana.and_controller_damage" => Some(self.render_mana(canonical, ability)),
            "mana.add_for_artifact_count" => {
                Some(self.render_action(canonical, ability, super::count_mana::render))
            }
            "mana.add_for_source_counter" => {
                Some(self.render_mana_from_source_counter(canonical, ability))
            }
            "mana.add_and_change_source_counter" => Some(
                super::land_mana_render::render_mana_and_source_counter(self, canonical, ability),
            ),
            "mana.add_choice_sequence" => Some(self.render_mana_choices(canonical, ability)),
            "mana.conditional" => {
                Some(self.render_action(canonical, ability, super::super::mana_render::render))
            }
            "replacement.basic_land_mana_addition" => Some(self.render_action(
                canonical,
                ability,
                super::land_mana_render::render_temporary_basic_land_mana_addition,
            )),
            _ => None,
        }
    }

    fn render_counter_effect_body(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Option<Result<RulesTextBlock, RulesTextErrorKind>> {
        match mechanic {
            "trigger.end_step_death_count_counter_distribution"
            | "trigger.source_death_counter_distribution" => Some(self.render_action(
                canonical,
                ability,
                super::super::counter_distribution_render::render,
            )),
            "trigger.source_death_duplicate_counters" => Some(self.render_action(
                canonical,
                ability,
                super::super::source_counter_render::render_source_death_counter_copy,
            )),
            "counter.move_chosen" => Some(self.render_action(
                canonical,
                ability,
                super::super::source_counter_render::render_chosen_counter_move,
            )),
            "counter.source_count_mass_damage" => Some(self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_source_counter_mass_damage,
            )),
            "counter.source_count_controller_life" => Some(self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_source_counter_controller_life,
            )),
            "counter.source_count_target_damage" => Some(self.render_action(
                canonical,
                ability,
                super::super::source_counter_render::render_source_counter_target_damage,
            )),
            "trigger.source_upkeep_optional_counter" => Some(self.render_action(
                canonical,
                ability,
                super::super::trigger_dynamic_render::render_counter_trigger,
            )),
            "counter.attached_source_count_target_damage" => Some(self.render_action(
                canonical,
                ability,
                super::super::attached_source_counter_render::render,
            )),
            "counter.bolster" | "counter.bolster.reminder" => {
                Some(self.render_action(canonical, ability, super::super::bolster_render::render))
            }
            "counter.controlled_creature_minus_one" => {
                Some(self.render_action(canonical, ability, super::super::blight_render::render))
            }
            "counter.time_travel" => Some(self.render_action(
                canonical,
                ability,
                super::super::time_travel_render::render,
            )),
            "counter.proliferate" => Some(self.render_action(
                canonical,
                ability,
                super::super::proliferate_render::render,
            )),
            _ => None,
        }
    }

    /// Damage, life, card-flow and modal outcomes. Split from the preceding
    /// dispatch so neither arm list outgrows the function limit.
    fn render_damage_and_outcome_body(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        match mechanic {
            "card_flow.card_name_reveal_top_card" => self.render_action(
                canonical,
                ability,
                super::super::misc_render::render_card_name_reveal_top_card,
            ),
            "counter.source_count_mass_damage" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_source_counter_mass_damage,
            ),
            "damage.half_additional_cost_power" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_additional_cost_half_power_damage,
            ),
            "damage.target_hand_white_count" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_target_hand_white_damage,
            ),
            "damage.targeted_numeric" => self.render_numeric_damage(canonical, ability),
            "damage.source_power_to_combat_creature" => self.render_action(
                canonical,
                ability,
                super::super::activated_power_damage_render::render,
            ),
            "damage.targeted_then_scry" => {
                self.render_action(canonical, ability, super::super::damage_scry_render::render)
            }
            "continuous.bounded_gain_control" => self.render_action(
                canonical,
                ability,
                super::super::planeswalker_effect_render::control,
            ),
            "continuous.pump_keyword_then_scry" => self.render_action(
                canonical,
                ability,
                super::super::planeswalker_effect_render::pump_scry,
            ),
            "permanent.untap_controlled_creatures" => self.render_action(
                canonical,
                ability,
                super::super::planeswalker_effect_render::untap,
            ),
            "draw.each_player_numeric" => self.render_action(
                canonical,
                ability,
                super::super::planeswalker_effect_render::each_player_draw,
            ),
            "damage.each_opponent_numeric" => self.render_action(
                canonical,
                ability,
                super::super::each_opponent_damage_render::render,
            ),
            "damage.cast_each_opponent" => self.render_action(
                canonical,
                ability,
                super::super::each_opponent_damage_render::render_cast,
            ),
            "damage.cast_event_player" => self.render_action(
                canonical,
                ability,
                super::super::each_opponent_damage_render::render_caster,
            ),
            "damage.controlled_entry_each_opponent" | "damage.landfall_each_opponent" => self
                .render_action(
                    canonical,
                    ability,
                    super::super::each_opponent_damage_render::render_controlled_entry,
                ),
            "damage.targeted_power_exchange" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_power_exchange,
            ),
            "damage.chosen_x_unpreventable_creature" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_unpreventable_creature_damage,
            ),
            "damage.targeted_keyword_removal" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_targeted_damage_and_keyword_removal,
            ),
            "damage.conditional_additional_cost_land" => self.render_action(
                canonical,
                ability,
                super::super::action_render::render_conditional_additional_cost_damage,
            ),
            "damage.conditional_snow_swamp" => self.render_action(
                canonical,
                ability,
                super::super::conditional_snow_damage_render::render,
            ),
            "damage.multi_target_numeric" | "damage.multi_target_distinct_choosers" => self
                .render_action(
                    canonical,
                    ability,
                    super::super::numeric_render::render_multi_target_damage,
                ),
            "damage.targeted_and_controller_numeric" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_target_and_controller_damage,
            ),
            "damage.half_chosen_x_target_and_controller" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_half_chosen_x_target_and_controller_damage,
            ),
            "damage.targeted_attacked_player_and_controller_numeric" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_attacked_player_and_controller_damage,
            ),
            "damage.controlled_basic_land_count_split" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_controlled_basic_land_split_damage,
            ),
            "damage.targeted_and_controller_life_gain"
            | "damage.targeted_and_controller_life_gain_separate_sentence" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_targeted_damage_and_controller_life_gain,
            ),
            "damage.from_each_announced_source" => self.render_action(
                canonical,
                ability,
                super::super::damage_from_each_render::render,
            ),
            "damage.from_each_creature_to_itself" => self.render_action(
                canonical,
                ability,
                super::super::damage_from_each_render::render_self_damage,
            ),
            "damage.from_filtered_battlefield_sources"
            | "trigger.damage_from_filtered_battlefield_sources" => self.render_action(
                canonical,
                ability,
                super::super::filtered_source_damage_render::render,
            ),
            "damage.mass_numeric_selector"
            | "damage.mass_additional_cost_object_power"
            | "damage.source_zone_change_mass" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_mass_damage,
            ),
            "damage.even_division" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_evenly_divided_damage,
            ),
            "damage.target_opponent_creature_even_division"
            | "damage.target_controller_even_division" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_target_opponent_creature_even_division,
            ),
            "damage.chosen_division" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_chosen_division_damage,
            ),
            "damage.controller_turn_total" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_controller_turn_damage,
            ),
            "life.gain_filtered_damage_turn_total" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_filtered_turn_damage_life_gain,
            ),
            "stack.counter_or_zone.destroy"
            | "life.change_or_damage.prevention"
            | "zone.destroy_or_destruction.remove_damage"
            | "zone.destroy_all_or_noncolor"
            | "counter.change_target_choice"
            | "continuous.self_power_toughness_and_keyword_choice_until_end_of_turn" => {
                let renderer = match mechanic {
            "layout.class_level" | "layout.class_level_trigger" | "trigger.draw_card" => super::super::class_render::render,
                    "stack.counter_or_zone.destroy" => {
                        super::super::modal_render::render_counter_or_destroy
                    }
                    "life.change_or_damage.prevention" => {
                        super::super::modal_render::render_life_or_prevention
                    }
                    "zone.destroy_or_destruction.remove_damage" => {
                        super::super::modal_render::render_attachment_destroy_or_destruction_replacement
                    }
                    "zone.destroy_all_or_noncolor" => {
                        super::super::modal_render::render_destroy_all_or_noncolor
                    }
                    "counter.change_target_choice" => {
                        super::super::modal_render::render_counter_choice
                    }
                    _ => super::super::modal_render::render_self_pump_keyword_choice,
                };
                self.render_action(canonical, ability, renderer)
            }
            "random.uncalled_object_coins" => self.render_action(
                canonical,
                ability,
                super::super::object_coin_flips_render::render,
            ),
            "random.binary_outcome" => self.render_action(
                canonical,
                ability,
                super::super::random_render::render_random_binary,
            ),
            "random.coin_flip_life_stakes" => self.render_action(
                canonical,
                ability,
                super::super::random_render::render_coin_flip_life_stakes,
            ),
            "random.repeated_coin_flip_damage" => self.render_action(
                canonical,
                ability,
                super::super::random_render::render_repeated_coin_flip_damage,
            ),
            "trigger.combat_damage_return_creature_with_mutate"
            | "upkeep.cumulative_payment"
            | "upkeep.cumulative_life_payment"
            | "upkeep.cumulative_sacrifice_land_payment"
            | "choice.upkeep_land_type_landwalk"
            | "counter.music_and_granted_ability"
            | "zone.return_grant_upkeep_exile" => {
                self.render_custom_ability(canonical, ability, mechanic)
            }
            _ => self.render_extended_ability(canonical, ability, mechanic),
        }
    }

    fn render_ordered_card_choice(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Option<Result<RulesTextBlock, RulesTextErrorKind>> {
        let renderer = match mechanic {
            "continuous.attached_object_colors_of_choice" => {
                super::super::misc_render_leg::render_attached_colors_choice
            }
            "continuous.target_colors_of_choice" => {
                super::super::misc_render_leg::render_target_colors_choice
            }

            "layout.class_level" | "layout.class_level_trigger" | "trigger.draw_card" => {
                super::super::class_render::render
            }
            "discard.revealed_nonland"
            | "discard.revealed_nonland.surveil"
            | "discard.revealed_nonland.surveil.reminder" => {
                super::super::hand_discard_render::render
            }
            "discard.targeted_chosen_count" => {
                super::super::misc_render::render_look_at_hand_and_choose_discard
            }
            "draw.then_put_chosen_on_library" => {
                super::super::misc_render::render_draw_then_put_chosen_on_library
            }
            "resource.each_player_fractional_loss" => {
                super::super::misc_render::render_each_player_fractional_resources
            }
            "resource.each_player_may_discard_up_to_then_damage" => {
                super::super::misc_render::render_each_player_may_discard_up_to_damage
            }
            "zone.each_player_may_put_permanent_from_hand" => {
                super::super::misc_render_leg::render_each_player_may_put_permanent_from_hand
            }
            _ => return None,
        };
        Some(self.render_action(canonical, ability, renderer))
    }

    fn render_continuous_pump(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let renderer = match mechanic {
            "layout.class_level" | "layout.class_level_trigger" | "trigger.draw_card" => {
                super::super::class_render::render
            }
            "continuous.target_power_toughness_and_keyword_until_end_of_turn" => {
                super::super::action_render::render_combined_pump_keyword
            }
            "modify.source_power_toughness_becomes_blocked_eot" => {
                super::super::action_render::render_blocked_pump
            }
            "modify.source_power_toughness_blocks_eot" => {
                super::super::action_render::render_blocking_pump
            }
            "modify.source_power_toughness_combat_block_eot" => {
                super::super::action_render::render_source_pump
            }
            "modify.source_power_toughness_combat_attack_eot"
            | "modify.source_power_toughness_combat_unblocked_eoc" => {
                super::super::source_combat_pump_render::render
            }
            "modify.source_power_toughness_turn_unblocked" => {
                super::super::source_combat_pump_render::render_unblocked_until_end_of_turn
            }
            "continuous.object_set_power_toughness_until_end_of_turn" => {
                super::super::action_render::render_complete_object_set_pump
            }
            "continuous.object_set_pump_pair_until_end_of_turn" => {
                super::super::action_render::render_object_set_pump_pair
            }
            _ => unreachable!("validated continuous pump mechanic"),
        };
        self.render_action(canonical, ability, renderer)
    }

    fn render_set_color(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        Ok(RulesTextBlock {
            source: super::super::RulesTextBlockSource::Ability(canonical.id),
            tokens: super::super::continuous_render::render_set_color(self.catalog, face, ability)?,
        })
    }
}

type ActionRenderer = fn(
    &crate::DefinitionCatalog,
    crate::AbilitySource<'_>,
    &AbilityDefinition,
) -> Result<Vec<super::RulesTextToken>, RulesTextErrorKind>;

/// Additional composed instructions and ability words with their own renderers.
fn additional_renderer(mechanic: &str) -> Option<ActionRenderer> {
    Some(match mechanic {
        "trigger.upkeep_choose_one" => super::super::attached_trigger_render::upkeep_modal,
        "trigger.attached_equipment_destroy_attached_creature" => {
            super::super::attached_trigger_render::equipment_upkeep
        }
        "trigger.attached_controller_upkeep_reveal_top_land_destroy_else_pump" => {
            super::super::attached_trigger_render::land_branch
        }
        "trigger.attached_payment_attached_creature_combat_payment_or_destroy" => {
            super::super::attached_trigger_render::combat_payment
        }
        "trigger.attached_payment_tapped_nonmana_activation_counter_or_destroy" => {
            super::super::attached_trigger_render::activation_counter
        }

        "trigger.source_attacks_hand_size_pump" => {
            super::super::source_attack_condition_render::hand_size
        }
        "trigger.source_attacks_double_counters_power_draw" => {
            super::super::source_attack_condition_render::double_counters
        }
        "counter.source_entry_attached_object" => {
            super::super::attachment_counter_trigger_render::entry
        }
        "draw.attached_death_source_counter_count" => {
            super::super::attachment_counter_trigger_render::death_draw
        }
        "trigger.attached_departure_controller_returns_source" => {
            super::super::trigger_attached_controller_return_render::render
        }
        "attachment.shared_type_recovery" => {
            super::super::trigger_attached_creature_type_return_render::render
        }
        "zone.return_attachment_target_group_attached_to_host" => {
            super::super::entry_aura_equipment_return_render::render
        }
        "trigger.entry_optional_private_nonland_discard" => {
            super::super::trigger_entry_optional_hand_discard_render::render
        }
        "trigger.attached_damage_destroy" => {
            super::super::trigger_attached_damage_destroy_render::render
        }
        "zone.sacrifice_granting_source_then_draw" => {
            super::super::granting_source_controller_sacrifice_draw_render::render
        }
        "zone.return_attached_permanent_from_graveyard_or_exile" => {
            super::super::attached_permanent_return_render::render
        }
        "draw.enchanted_opponent_may_draw" => super::super::enchanted_opponent_draw_render::render,
        "continuous.temporary_control" => super::super::temporary_control_until_end_render::render,
        "trigger.attached_upkeep_sacrifice_and_create_token"
        | "trigger.aura_enters_tap_and_create_token" => {
            super::super::trigger_attachment_token_render::render
        }
        "object.create_token_with_attachment_counters" => {
            super::super::attachment_counter_token_render::render
        }
        "adamant.draw_then_scry"
        | "mana.spent.draw_then_scry"
        | "adamant.entry"
        | "adamant.spell"
        | "adamant.trigger"
        | "mana.spent.entry"
        | "mana.spent.spell"
        | "mana.spent.trigger" => super::super::adamant_render::render,
        "infusion.static"
        | "infusion.trigger"
        | "life_gain_history.trigger"
        | "infusion.destroy_rider"
        | "life_gain_history.destroy_rider" => super::super::infusion_render::render,
        "spell.teamwork" => super::super::teamwork_render::render,
        "library.search_basic_land_to_hand" => {
            super::super::library_search_render::render_basic_land_to_hand
        }
        "library.reveal_creature_with_counters_and_hexproof" => {
            super::super::revealed_creature_render::render
        }
        "library.public_piles" => super::super::public_library_pile_render::render,
        "zone.mill_until_and_reanimate" => super::super::library_mill_walk_render::render,
        "draw.bounded_players" => super::super::bounded_player_draw_render::render,
        "spell.simultaneous_sacrifice"
        | "trigger.entry_opponents_sacrifice_creature"
        | "trigger.attack_sacrifice_then_crafted_attacker" => {
            super::super::simultaneous_sacrifice_render::render
        }
        "take-initiative" => super::super::initiative_render::render,
        "trigger.alliance" | "trigger.other_controlled_creature_entry" => {
            super::super::alliance_render::render
        }
        "object.endure" | "object.endure.reminder" => super::super::endure_render::render,
        "keyword.afterlife" => super::super::afterlife_render::render,
        "keyword.fabricate" | "keyword.fabricate.reminder" => {
            super::super::fabricate_render::render
        }
        "continuous.object_set_keyword_until_end_of_turn" => {
            super::super::action_render::render_object_set_keyword
        }
        "continuous.object_set_keyword_pair_until_end_of_turn" => {
            super::super::action_render::render_object_set_keyword_pair
        }
        "attachment.become_aura_until_paid" => super::super::licid_render::render,
        "card_flow.recruit" => super::super::recruit_render::render,
        "card_flow.learn" => super::super::learn_render::render,
        "coven.trigger" => super::super::coven_render::render,
        "spell_mastery.composed" | "spell_mastery.conditional" | "spell_mastery.static" => {
            super::super::spell_mastery_render::render
        }
        "clash" => super::super::clash_render::render,
        "undergrowth.entry"
        | "undergrowth.entry_number"
        | "undergrowth.life"
        | "undergrowth.damage"
        | "graveyard_count.entry"
        | "graveyard_count.entry_number"
        | "graveyard_count.damage" => super::super::undergrowth_render::render,
        "support" => super::super::support_render::render,
        "room.unlock" | "room.doors" => super::super::room_render::render,
        "room.door_unlock.create_token"
        | "room.door_unlock.counters"
        | "room.door_unlock.targeted_damage" => super::super::room_door_trigger_render::render,
        "trigger.controller_end_step_each_opponent_damage" => {
            super::super::each_opponent_damage_render::render_controller_end_step
        }
        "saga.chapter" => super::super::saga_render::render,
        "card_flow.discard_unless_waterbend" => super::super::waterbend_render::render,
        "object.adapt" | "object.adapt.reminder" | "layout.convert_then_adapt" => {
            super::super::adapt_render::render
        }
        "layout.class_level" | "layout.class_level_trigger" | "trigger.draw_card" => {
            super::super::class_render::render
        }
        "trigger.pack_tactics" | "trigger.source_attacks_total_power" => {
            super::super::pack_tactics_render::render
        }
        "trigger.battalion" | "trigger.source_with_two_other_attackers" => {
            super::super::battalion_render::render
        }
        "trigger.valiant" | "trigger.source_first_friendly_target" => {
            super::super::valiant_render::render
        }
        "trigger.flurry" | "trigger.controller_second_spell" => super::super::flurry_render::render,
        "trigger.day_night_change_draw" => super::super::day_change_render::render,
        "trigger.eerie" | "trigger.enchantment_entry_or_full_room_unlock" => {
            super::super::eerie_render::render
        }
        "trigger.constellation" | "trigger.enchantment_entry" => {
            super::super::constellation_render::render
        }
        "trigger.kinship" => super::super::kinship_render::render,
        "trigger.inspired" | "trigger.source_becomes_untapped" => {
            super::super::inspired_render::render
        }
        "keyword.sunburst.entry" => super::super::sunburst_render::render,
        "keyword.compleated.entry" => super::super::compleated_render::render,
        "converge.entry_draw" | "mana.colors_spent.entry_draw" => {
            super::super::converge_entry_draw_render::render
        }
        "converge.draw"
        | "converge.draw_discard"
        | "converge.damage"
        | "converge.counters"
        | "mana.colors_spent.draw"
        | "mana.colors_spent.draw_discard"
        | "mana.colors_spent.damage"
        | "mana.colors_spent.counters" => super::super::converge_consumers_render::render,
        "converge.entry_counters" | "converge.tokens" | "converge.discard" => {
            super::super::converge_render::render
        }
        "mana.colors_spent.entry_counters"
        | "mana.colors_spent.tokens"
        | "mana.colors_spent.discard" => super::super::converge_render::render_without_ability_word,
        "domain.basic_land_type_life_gain" | "domain.basic_land_type_draw" => {
            super::super::domain_render::render
        }
        "ascend.controller_designation_if_else" => super::super::ascend_branch_render::render,
        "addendum.spell" => super::super::addendum_render::render,
        "ferocious.instead" | "ferocious.activation" | "ferocious.entry" | "ferocious.attack" => {
            super::super::ferocious_render::render
        }
        "counter.object_set" => super::super::counter_set_render::render,
        "counter.fixed_step" => super::super::fixed_step_counter_render::render,
        "counter.fixed_step_set" => super::super::counter_set_render::render_step,
        "counter.per_object_value" => super::super::counter_set_render::render_per_object,
        "lieutenant.trigger" | "commander_control.trigger" => {
            super::super::lieutenant_render::render
        }
        "celebration.trigger" | "entry_history.trigger" => super::super::celebration_render::render,
        "hellbent.trigger" => super::super::hellbent_render::render,
        "void.trigger"
        | "void.instead"
        | "turn_history.void_trigger"
        | "turn_history.void_instead" => super::super::void_render::render,
        "morbid.trigger"
        | "death_history.trigger"
        | "trigger.death_history_source_counter_if_any"
        | "morbid.entry_counters"
        | "death_history.entry_counters" => super::super::morbid_render::render,
        _ => return None,
    })
}
