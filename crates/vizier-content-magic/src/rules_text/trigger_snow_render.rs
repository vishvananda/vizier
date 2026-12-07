//! Rules-text renderers for snow-dependent triggers.

use vizier_rules::{Operation, QueryKind};

use super::fragments::{TokenBuilder, object_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, ManaSpendRestrictionDefinition};

pub(super) fn render_upkeep_snow_land_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "upkeep snow-land damage program",
        ))?;
    if !program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::ControlledSnowLandCount,
                ..
            }
        )
    }) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "upkeep snow-land count query",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of each player's upkeep, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals damage to that player equal to the number of snow lands they control.");
    Ok(output.finish())
}

pub(super) fn render_island_mana_conditional_snow_bonus(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "conditional snow mana program",
        ))?;
    let has_snow_query = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::ObjectIsSnow,
                ..
            }
        )
    });
    if !has_snow_query
        || ability.resolution_mana_spend_restrictions.as_slice()
            != [ManaSpendRestrictionDefinition::PayCumulativeUpkeep]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "conditional restricted snow mana program",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever an Island is tapped for mana, its controller may add an additional {U}. If that Island is snow, its controller may add an additional {U}{U} instead. Spend this mana only to pay cumulative upkeep costs.");
    Ok(output.finish())
}
