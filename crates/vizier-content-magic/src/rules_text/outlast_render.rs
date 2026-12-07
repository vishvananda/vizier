//! Reconstruct the keyword from its typed activation and counter program.
use super::decode::ProgramDecoder;
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if super::artifact_animation_render::mechanic_name(catalog, ability) != Some("keyword.outlast")
    {
        return Ok(None);
    }
    let bad = || RulesTextErrorKind::InvalidProgramShape("outlast activation and counter");
    let activation = ability.activation.as_ref().ok_or_else(bad)?;
    let program = catalog
        .program(ability.programs.resolution.ok_or_else(bad)?)
        .ok_or_else(bad)?;
    let change = ProgramDecoder::new(program)?.counter_change()?;
    if ability.kind != crate::AbilityKind::Activated
        || activation.timing != crate::ActivationTiming::Sorcery
        || !activation.taps_source
        || activation.source_disposition != crate::ActivationSourceDisposition::None
        || change.counter != crate::CounterKind::PlusOnePlusOne
        || change.amount != Some(crate::NumberExpr::Constant(1))
        || change.maximum_total.is_some()
        || !ability.targets.is_empty()
        || !ability.additional_costs.is_empty()
    {
        return Err(bad());
    }
    let cost = catalog
        .cost(activation.mana_cost.ok_or_else(bad)?)
        .ok_or_else(bad)?;
    let mut tokens = vec![RulesTextToken::Text("Outlast ".to_owned())];
    if cost.symbols.is_empty() {
        tokens.push(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(0)));
    }
    tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    Ok(Some(tokens))
}

pub(super) fn grant(
    catalog: &DefinitionCatalog,
    selector: &crate::StaticSelectorDefinition,
    granted: &AbilityDefinition,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let Some(mut keyword) = render(catalog, granted)? else {
        return Ok(None);
    };
    // The subject uses the same selector renderer as all other static grants.
    let mut tokens =
        super::static_render::static_subject_with_types(catalog, Some(selector), true, true)?.0;
    tokens.push(RulesTextToken::Text(" have ".to_owned()));
    keyword[0] = RulesTextToken::Text("outlast ".to_owned());
    tokens.extend(keyword);
    tokens.push(RulesTextToken::Text(".".to_owned()));
    Ok(Some(tokens))
}
