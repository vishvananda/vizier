use crate::{
    AbilityDefinition, BasicLandType, DefinitionCatalog, StaticContribution, StaticObjectRelation,
    StaticOperation, StaticSelectorDefinition, decode_static_operations,
};
use vizier_rules::Program;

use super::{RulesTextErrorKind, RulesTextToken};

pub(super) fn single_static_contribution(
    ability: &AbilityDefinition,
) -> Result<Option<&StaticContribution>, RulesTextErrorKind> {
    if ability.static_contributions.len() > 1 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one public static contribution",
        ));
    }
    Ok(ability.static_contributions.first())
}

pub(super) fn static_program<'catalog>(
    catalog: &'catalog DefinitionCatalog,
    ability: &AbilityDefinition,
    contribution: Option<&StaticContribution>,
) -> Result<&'catalog Program, RulesTextErrorKind> {
    let program_id = contribution
        .map(|value| value.program)
        .or_else(|| ability.programs.continuous.first().copied())
        .or_else(|| ability.primary_program())
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "static contribution program",
        ))?;
    let program = catalog
        .program(program_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered static contribution program",
        ))?;
    Ok(program)
}

pub(super) fn static_operations(
    program: &Program,
) -> Result<Vec<StaticOperation>, RulesTextErrorKind> {
    decode_static_operations(program)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("registered typed static operation"))
}

pub(super) fn render_basic_land_mana_replacements(
    operations: &[StaticOperation],
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if !operations
        .iter()
        .all(|operation| matches!(operation, StaticOperation::ReplaceBasicLandMana { .. }))
    {
        return Ok(None);
    }
    let replacements = operations
        .iter()
        .filter_map(|operation| match operation {
            StaticOperation::ReplaceBasicLandMana { from, to } => {
                let land = match from {
                    BasicLandType::Plains => "Plains",
                    BasicLandType::Island => "Islands",
                    BasicLandType::Swamp => "Swamps",
                    BasicLandType::Mountain => "Mountains",
                    BasicLandType::Forest => "Forests",
                };
                let mana = match to {
                    crate::ManaColor::White => "W",
                    crate::ManaColor::Blue => "U",
                    crate::ManaColor::Black => "B",
                    crate::ManaColor::Red => "R",
                    crate::ManaColor::Green => "G",
                    crate::ManaColor::Colorless => "C",
                };
                Some(format!("{land} produce {{{mana}}}"))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    let body = match replacements.as_slice() {
        [] => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "mana replacement list",
            ));
        }
        [single] => single.clone(),
        values => {
            let (last, rest) = values.split_last().expect("nonempty replacement list");
            format!("{}, and {last}", rest.join(", "))
        }
    };
    Ok(Some(vec![RulesTextToken::Text(format!(
        "If tapped for mana, {body} instead of any other type."
    ))]))
}

pub(super) fn render_attached_chosen_basic_land_type(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if selector.is_some_and(|value| value.object_relation == StaticObjectRelation::Any) {
        Ok(vec![RulesTextToken::Text(
            "Basic lands of the first chosen type are the second chosen type.".to_owned(),
        )])
    } else {
        super::render_attached_rule(catalog, selector, " is the chosen type.")
    }
}
