use super::fragments::{TokenBuilder, ability_activation_prefix};
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, ManaSymbol};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("reversible Aura form");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let (end_cost, _) = crate::licid::decode_resolution(program).ok_or_else(invalid)?;
    crate::licid::enchant_ability(catalog, ability).ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    if ability.kind != crate::AbilityKind::Activated
        || !matches!(ability.targets.as_slice(), [target] if target.minimum == 1 && target.maximum == 1
            && target.predicate == crate::TargetPredicate::PermanentTypes(vec![creature]))
    {
        return Err(invalid());
    }

    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("This creature loses this ability and becomes an Aura enchantment with enchant creature. Attach it to target creature. You may pay ");
    output.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(end_cost)));
    output.text(" to end this effect.");
    Ok(output.finish())
}
