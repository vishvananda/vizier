use super::{RulesTextErrorKind, RulesTextToken, render_attached_rule};
use crate::{DefinitionCatalog, StaticSelectorDefinition};

pub(super) const SUFFIX: &str =
    " can't be blocked unless it's attacking its owner or a permanent its owner controls.";

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_attached_rule(catalog, selector, SUFFIX)
}

pub(super) fn render_combined(
    catalog: &DefinitionCatalog,
    contribution: Option<&crate::StaticContribution>,
    operations: &[crate::StaticOperation],
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    let [
        crate::StaticOperation::ModifyPowerToughness {
            power,
            toughness,
            keyword: None,
        },
        crate::StaticOperation::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent,
    ] = operations
    else {
        return None;
    };
    Some((|| {
        let mut output = super::TokenBuilder::default();
        let (subject, singular) =
            super::static_subject(catalog, contribution.map(|value| &value.selector), true)?;
        if !singular {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "singular owner-bound evasion subject",
            ));
        }
        output.extend(subject);
        output.text(" gets ");
        super::append_power_toughness_modifier(
            &mut output,
            crate::NumberExpr::Constant(*power),
            crate::NumberExpr::Constant(*toughness),
        );
        output.text(" and");
        output.text(SUFFIX);
        Ok(output.finish())
    })())
}
