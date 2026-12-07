use super::{
    AbilityDefinition, CanonicalAbility, RulesTextBlock, RulesTextErrorKind, RulesTextRenderer,
};

impl RulesTextRenderer<'_> {
    pub(super) fn render_attachment_grant(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        match mechanic {
            "continuous.target_chosen_color_protection_until_end_of_turn" => self.render_action(
                canonical,
                ability,
                super::super::chosen_color_protection_render::render,
            ),
            "continuous.attached_creature_type_keyword_grant_until_end_of_turn" => self
                .render_action(
                    canonical,
                    ability,
                    super::super::attached_type_grant_render::render,
                ),
            _ => self.render_extended_ability_rest(canonical, ability, mechanic),
        }
    }
}
