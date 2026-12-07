//! Decode the shared-color envelope, then use each ordinary effect's decoder.
use super::{
    action_render, continuous_render, numeric_render,
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TargetPredicate};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("radiance");
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let TargetPredicate::PermanentTypes(types) = &target.predicate else {
        return Err(invalid());
    };
    let [ty] = types.as_slice() else {
        return Err(invalid());
    };
    let ty = [
        crate::PermanentType::Artifact,
        crate::PermanentType::Creature,
        crate::PermanentType::Enchantment,
        crate::PermanentType::Land,
        crate::PermanentType::Planeswalker,
    ]
    .into_iter()
    .find(|kind| catalog.registries.card_types.id_for(kind.oracle_name()) == Some(*ty))
    .ok_or_else(invalid)?;
    let noun = ty.oracle_name().to_lowercase();
    let mask = ty.runtime_bit();
    let id = ability.programs.resolution.ok_or_else(invalid)?;
    let program = catalog.program(id).ok_or_else(invalid)?;
    let ordinary = crate::radiance_program::ordinary(program, mask).ok_or_else(invalid)?;
    let mechanic = &catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or_else(invalid)?
        .external_id;
    let (labelled, effect) = mechanic
        .strip_prefix("radiance.")
        .map(|s| (true, s))
        .or_else(|| mechanic.strip_prefix("shared_color.").map(|s| (false, s)))
        .ok_or_else(invalid)?;
    let mut decoded = catalog.clone();
    decoded.programs[id.index() as usize] = ordinary;
    let mut tokens = match effect {
        "destroy" => action_render::render_destroy(&decoded, face, ability, true)?,
        "damage" => numeric_render::render_damage(&decoded, face, ability)?,
        "pump" => action_render::render_pump(&decoded, face, ability)?,
        "keyword" => continuous_render::render_grant_keyword(&decoded, face, ability)?,
        _ => return Err(invalid()),
    };
    let position = tokens
        .iter()
        .position(|token| matches!(token, RulesTextToken::CardType(id, _) if *id == types[0]))
        .ok_or_else(invalid)?;
    tokens.insert(
        position + 1,
        RulesTextToken::Text(format!(
            " and each other {noun} that shares a color with it"
        )),
    );
    for token in &mut tokens {
        if let RulesTextToken::Text(text) = token {
            *text = text.replace(" gets ", " get ").replace(" gains ", " gain ");
        }
    }
    if labelled {
        tokens.insert(0, RulesTextToken::Text("Radiance — ".to_owned()));
    }
    Ok(tokens)
}
