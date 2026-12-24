//! Render a no-effect spell from its typed additional cost.
use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AdditionalCostDefinition, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: crate::AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("cost-only spell");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if ability.kind != crate::AbilityKind::Spell
        || !ability.targets.is_empty()
        || !matches!(
            ability.additional_costs.as_slice(),
            [AdditionalCostDefinition::CollectEvidence(_)
                | AdditionalCostDefinition::Flash(_)
                | AdditionalCostDefinition::Behold { .. }
                | AdditionalCostDefinition::SacrificePermanent(_)
                | AdditionalCostDefinition::ReturnPermanentsToHand { .. }
                | AdditionalCostDefinition::ExileCardsFromYourGraveyard { .. }
                | AdditionalCostDefinition::Waterbend(_)]
        )
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
        || !program.required_capabilities.is_empty()
        || program.operations != [vizier_rules::Operation::Return]
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    super::fragments::append_spell_additional_costs(catalog, &mut output, ability)?;
    let mut tokens = output.finish();
    if let Some(RulesTextToken::Text(last)) = tokens.last_mut() {
        *last = last.trim_end().to_owned();
    }
    Ok(tokens)
}

pub(super) fn with_cost(
    renderer: &super::RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<Result<super::token::RulesTextBlock, RulesTextErrorKind>> {
    if ability.kind != crate::AbilityKind::Spell
        || !matches!(
            ability.additional_costs.as_slice(),
            [AdditionalCostDefinition::CollectEvidence(_)
                | AdditionalCostDefinition::Flash(_)
                | AdditionalCostDefinition::Behold { .. }
                | AdditionalCostDefinition::DiscardChosenCard
                | AdditionalCostDefinition::Waterbend(_)]
        )
        || ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| program.operations == [vizier_rules::Operation::Return])
    {
        return None;
    }
    Some((|| {
        let mut body = ability.clone();
        body.additional_costs.clear();
        let mut block = renderer.render_primary_ability_effects(&body)?;
        let mut output = TokenBuilder::default();
        super::fragments::append_spell_additional_costs(catalog, &mut output, ability)?;
        output.extend(block.tokens);
        block.tokens = output.finish();
        Ok(block)
    })())
}

pub(super) fn handles_mechanic(mechanic: &str) -> bool {
    matches!(
        mechanic,
        "collect_evidence.additional_cost"
            | "casting.behold"
            | "casting.paid_flash"
            | "casting.sacrifice_permanent"
            | "casting.tap_permanents"
            | "casting.return_permanent"
            | "casting.exile_graveyard_cards"
            | "casting.waterbend"
    )
}
