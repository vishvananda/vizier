//! Dispatch rendering for attachment event actions.
use super::super::render::attached_event_render;
use super::{
    AbilityDefinition, CanonicalAbility, RulesTextBlock, RulesTextErrorKind, RulesTextRenderer,
};

impl RulesTextRenderer<'_> {
    pub(super) fn render_attachment_event(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Option<Result<RulesTextBlock, RulesTextErrorKind>> {
        Some(match mechanic {
            "trigger.attached_damage_controller_damage"
            | "trigger.attached_damage_destroy_attached_object"
            | "trigger.attached_damage_destroy_recipient"
            | "trigger.attached_damage_life_gain"
            | "trigger.attached_damage_player_chosen_discard"
            | "trigger.attached_tap_destroy"
            | "trigger.draw_step_draw_choose_cards_pay_life_or_top" => {
                self.render_action(canonical, ability, attached_event_render::render)
            }
            "trigger.attached_object_event_destroy"
            | "trigger.attached_land_tap_damage_reattach" => self.render_action(
                canonical,
                ability,
                attached_event_render::render_new_attached_contract,
            ),
            _ => return None,
        })
    }
}
