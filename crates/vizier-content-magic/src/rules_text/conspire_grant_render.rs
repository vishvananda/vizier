//! Decode conspire's static grant through the same companion as printed conspire.
use super::{
    super::token::{RulesTextErrorKind, RulesTextToken},
    RulesTextRenderer,
};
use crate::{AbilityDefinition, SpellGrantFilter, StaticContribution};

pub(super) fn render(
    renderer: &RulesTextRenderer<'_>,
    contribution: &StaticContribution,
    granted: &AbilityDefinition,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if !matches!(
        contribution.selector.object_relation,
        crate::StaticObjectRelation::SpellsCastBySourceController(_)
    ) {
        return Ok(None);
    }
    let filter = contribution
        .selector
        .spell_grant_filter()
        .filter(|_| contribution.condition.is_none())
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "unqualified static spell grant",
        ))?;
    // The same spell-domain grant carrier can reference the typed Rebound
    // companion, whose source survives as a catalog definition after exile.
    if filter == SpellGrantFilter::InstantOrSorcery
        && granted
            .programs
            .resolution
            .and_then(|id| renderer.catalog.program(id))
            .is_some_and(|program| {
                program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        vizier_rules::Operation::ApplyAction {
                            kind: vizier_rules::ActionKind::ReboundChoice,
                            ..
                        }
                    )
                })
            })
    {
        renderer.render_ability(granted)?;
        return Ok(Some(vec![RulesTextToken::Text(
            "Instant and sorcery spells you control have rebound.".to_owned(),
        )]));
    }
    if granted
        .trigger
        .as_ref()
        .is_none_or(|trigger| trigger.captures != [crate::TriggerCapture::ConspirePaid])
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "conspire companion",
        ));
    }
    // Rendering the companion validates its entire typed cast/copy contract.
    renderer.render_ability(granted)?;
    let subject = match filter {
        SpellGrantFilter::All => "Each spell you cast".to_owned(),
        SpellGrantFilter::Noncreature => "Each noncreature spell you cast".to_owned(),
        SpellGrantFilter::InstantOrSorcery => "Each instant and sorcery spell you cast".to_owned(),
        SpellGrantFilter::NoncreatureFromExile => {
            "Each noncreature spell you cast from exile".to_owned()
        }
        SpellGrantFilter::InstantOrSorceryOfColors(mask) => {
            let colors = crate::ManaColor::ALL
                .into_iter()
                .filter(|color| *color != crate::ManaColor::Colorless)
                .filter(|color| mask & color.runtime_bit() != 0)
                .map(|color| match color {
                    crate::ManaColor::White => "white",
                    crate::ManaColor::Blue => "blue",
                    crate::ManaColor::Black => "black",
                    crate::ManaColor::Red => "red",
                    crate::ManaColor::Green => "green",
                    crate::ManaColor::Colorless => "",
                })
                .collect::<Vec<_>>()
                .join(" or ");
            format!("Each {colors} instant or sorcery spell you cast")
        }
    };
    Ok(Some(vec![RulesTextToken::Text(format!(
        "{subject} has conspire."
    ))]))
}
