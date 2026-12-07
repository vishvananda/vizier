//! Attached conditional keyword lists, reconstructed from their shared typed guard.
use super::fragments::TokenBuilder;
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefId, AbilityKind, DefinitionCatalog, PermanentSetQuantifier, StaticOperation,
    decode_static_operation,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    let first = catalog.ability(*ids.first()?)?;
    let [first_contribution] = first.static_contributions.as_slice() else {
        return None;
    };
    let condition = first_contribution.condition.as_ref()?;
    if condition.quantifier != PermanentSetQuantifier::AttachedObjectHasOtherAura
        || !super::attached_aura_characteristics_render::plain_attached_creature(
            catalog,
            &first_contribution.selector,
        )
    {
        return None;
    }
    let mut keywords = Vec::new();
    for id in ids {
        let ability = catalog.ability(*id)?;
        let [contribution] = ability.static_contributions.as_slice() else {
            return None;
        };
        if ability.kind != AbilityKind::Static
            || ability.owner != first.owner
            || contribution.condition.as_ref() != Some(condition)
            || contribution.selector != first_contribution.selector
        {
            return None;
        }
        let StaticOperation::GrantSelectedKeyword(keyword) =
            decode_static_operation(catalog.program(contribution.program)?).ok()?
        else {
            return None;
        };
        keywords.push(keyword);
    }
    Some((|| {
        let mut output = TokenBuilder::default();
        output.text("As long as ");
        output.extend(super::permanent_condition_render::render(
            catalog, condition,
        )?);
        output.text(", it has ");
        super::static_selected_render::append_keywords(&mut output, catalog, &keywords)?;
        output.text(".");
        Ok(output.finish())
    })())
}
