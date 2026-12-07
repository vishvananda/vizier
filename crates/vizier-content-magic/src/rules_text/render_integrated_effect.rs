use super::{CanonicalAbility, RulesTextBlock, RulesTextErrorKind, RulesTextRenderer};
use crate::AbilityDefinition;

impl RulesTextRenderer<'_> {
    pub(super) fn render_connive(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        self.render_action(canonical, ability, super::super::connive_render::render)
    }

    pub(super) fn render_integrated_effect(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Option<Result<RulesTextBlock, RulesTextErrorKind>> {
        let rendered = match mechanic {
            "copy.observed_spell" | "copy.observed_spell.reminder" => {
                self.render_action(canonical, ability, super::super::trigger_render::render_observed_spell_copy)
            }
            "stack.counter_observed_spell" => {
                self.render_action(canonical, ability, super::super::trigger_render::render_counter_observed_spell)
            }
            "trigger.copy_nonmana_activated_ability" => self.render_action(canonical, ability, super::super::trigger_copy_activation_render::render),
            "life.source_graveyard_opponents_loss" => self.render_action(canonical, ability, super::super::opponents_life_loss_render::render),
            "keyword.for_mirrodin" => self.render_action(canonical, ability, super::super::for_mirrodin_render::render),
            "keyword.living_weapon" => super::super::living_weapon_render::block(self, self.catalog, canonical, ability),
            "object.create_attached_token"
                if super::super::temporary_control_role_render::is_composite(
                    self.catalog,
                    ability,
                ) =>
            {
                self.render_action(
                    canonical,
                    ability,
                    super::super::temporary_control_role_render::render,
                )
            }
            "object.create_attached_token" => self.render_action(
                canonical,
                ability,
                super::super::role_token_render::render,
            ),
            "trigger.optional_mana_reflexive" => super::super::mana_reflexive_render::render(self, self.catalog, ability),
            "object.damage_then_create_attached_token" => self.render_action(canonical, ability, super::super::role_damage_render::render),
            "object.entry_reflexive_role" => self.render_action(canonical, ability, super::super::role_reflexive_render::render),
            "continuous.attached_land_animation" => self.render_action(canonical, ability, super::super::attached_animation_render::render),
            "zone.attached_land_death_source_return" => self.render_action(canonical, ability, super::super::source_successor_render::render),
            "object.activated_source_copy_token" => self.render_action(
                canonical,
                ability,
                super::activated_copy_token_render::render_plain_source_copy,
            ),
            "object.activated_copy_token_until_end_step" => self.render_action(
                canonical,
                ability,
                super::activated_copy_token_render::render,
            ),
            "object.self_copy_keyword_exception" => self.render_action(canonical, ability, super::token_copy_exception_render::render),
            "combat.cant_block_until_end_of_turn" | "combat.target_cannot_block_source_until_end_of_turn" | "combat.activated_cant_block_until_end_of_turn" => self.render_action(canonical, ability, super::super::rule_effect_render::render_cant_block),
            "attack.attached_creature_this_turn_if_able" => self.render_action(
                canonical,
                ability,
                super::super::rule_effect_attached_attack_render::render,
            ),
            "life.gain_controller_then_draw" => {
                self.render_life_gain_then_draw(canonical, ability)
            }
            "permanent.choose_tapped_state_then_draw" => {
                self.render_tap_state_choice_then_draw(canonical, ability)
            }
            "permanent.destroy_attached" => self.render_action(
                canonical,
                ability,
                super::super::attached_destroy_render::render,
            ),
            "trigger.attached_tap_life_loss" => self.render_action(
                canonical,
                ability,
                super::super::attached_tap_life_loss_render::render,
            ),

            "spell.copy_next_instant_or_sorcery_this_turn" => self.render_action(canonical, ability, super::super::next_spell_copy_render::render),
            "mana.target_player_next_spell_cascade" => self.render_action(canonical, ability, super::super::mana_next_spell_render::render),
            "zone.attached_creature_library_position" | "phasing.attached_creature_until_next_untap" => self.render_action(
                canonical, ability, super::super::attached_action_render::render,
            ),
            "trigger.upkeep_attached_controller_may_pay_damage_and_tap" => self.render_action(
                canonical,
                ability,
                super::super::trigger_attached_upkeep_render::render_upkeep_attached_controller_damage_and_tap,
            ),
            "trigger.upkeep_attached_random_discard_then_untap" => self.render_action(
                canonical,
                ability,
                super::super::trigger_attached_upkeep_random_discard_render::render,
            ),
            "trigger.upkeep_attached_controller_may_sacrifice_artifact_damage" => self
                .render_action(
                    canonical,
                    ability,
                    super::super::trigger_attached_upkeep_render::render_upkeep_attached_controller_may_sacrifice_artifact_damage,
                ),
            "combat.delayed_target_attacker_life_gain" => self.render_action(
                canonical,
                ability,
                super::super::trigger_unblocked_render::render_delayed_target_life_gain,
            ),
            "damage.redirection.creature_to_controller" => {
                self.render_prevention(canonical, ability)
            }
            "damage.prevention.attacking_colored_unless_paid" => self.render_action(
                canonical,
                ability,
                super::super::prevention_render::render_attacking_colored_combat_payment,
            ),
            "damage.prevention.combat_to_and_by_target_it" => self.render_action(
                canonical,
                ability,
                super::super::ordered_render::render_untap_and_prevent_combat_damage_it,
            ),
            _ => return None,
        };
        Some(rendered)
    }
}
