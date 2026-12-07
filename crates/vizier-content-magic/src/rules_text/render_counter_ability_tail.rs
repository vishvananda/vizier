use super::{
    AbilityDefinition, CanonicalAbility, RulesTextBlock, RulesTextErrorKind, RulesTextRenderer,
};

impl RulesTextRenderer<'_> {
    pub(super) fn render_historical_damage(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        self.render_action(
            canonical,
            ability,
            super::super::trigger_dynamic_render::render_historical_damage_trigger,
        )
    }
}
