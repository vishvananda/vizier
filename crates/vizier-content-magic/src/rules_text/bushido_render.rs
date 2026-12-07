use super::super::action_render::decode_source_pump;
use super::super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog, NumberExpr,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape("bushido ability"));
    }
    let (NumberExpr::Constant(power), NumberExpr::Constant(toughness)) =
        decode_source_pump(catalog, ability)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape("bushido amount"));
    };
    if power < 0 || power != toughness {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "bushido equal nonnegative pump",
        ));
    }
    Ok(vec![RulesTextToken::Text(format!(
        "Bushido {power} (Whenever this creature blocks or becomes blocked, it gets +{power}/+{power} until end of turn.)"
    ))])
}
