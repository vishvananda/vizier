use crate::AbilityDefinition;

use super::{CanonicalAbility, RulesTextBlock, RulesTextErrorKind, RulesTextRenderer};

impl RulesTextRenderer<'_> {
    pub(super) fn render_prevention(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        self.render_action(
            canonical,
            ability,
            super::super::prevention_render::render_prevention,
        )
    }
}
