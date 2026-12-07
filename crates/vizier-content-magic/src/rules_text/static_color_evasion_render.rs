use crate::{
    AbilitySource, DefinitionCatalog, ManaColor, StaticContribution, StaticSelectorDefinition,
    StaticTargetingOrigin,
};

use super::super::TermCase;
use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use super::static_subject;

pub(super) fn render_source(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    colors: &[ManaColor],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [color] = colors else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "renderable blocking colors",
        ));
    };
    Ok(super::render_source_rule(
        catalog,
        face,
        &format!(
            " can't be blocked by {} creatures.",
            super::super::color_name(*color)
        ),
    ))
}

pub(super) fn render_selected(
    catalog: &DefinitionCatalog,
    contribution: Option<&StaticContribution>,
    colors: &[ManaColor],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [color] = colors else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "renderable selected blocking colors",
        ));
    };
    super::render_attached_rule(
        catalog,
        contribution.map(|value| &value.selector),
        &format!(
            " can't be blocked by {} creatures.",
            super::super::color_name(*color)
        ),
    )
}

pub(super) fn render_targeting_restriction(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    origin: StaticTargetingOrigin,
    color: ManaColor,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let origin = match origin {
        StaticTargetingOrigin::Spell => "spells",
        StaticTargetingOrigin::Ability => "abilities",
        StaticTargetingOrigin::SpellOrAbility => "spells or abilities",
    };
    let (subject, _) = static_subject(catalog, selector, true)?;
    let mut output = TokenBuilder::default();
    output.extend(subject);
    output.text(" can't be the target of ");
    output.token(RulesTextToken::Color(color, TermCase::Lowercase));
    output.text(format!(" {origin} from "));
    output.token(RulesTextToken::Color(color, TermCase::Lowercase));
    output.text(" sources.");
    Ok(output.finish())
}
