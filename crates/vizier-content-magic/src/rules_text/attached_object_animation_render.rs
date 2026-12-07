use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, CardTypeChangeMode,
    DefinitionCatalog, PermanentType, StaticOperation, TargetPredicate, decode_static_operation,
};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, ability_activation_prefix};
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached basic-land animation");
    if ability.kind != AbilityKind::Activated
        || ability.activation.is_none()
        || ability.trigger.is_some()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached animation ability metadata",
        ));
    }

    let enchanted_subtype = enchanted_basic_land_subtype(catalog, face)?;
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached animation resolution program",
        ))?;
    let decoder = ProgramDecoder::new(resolution)?;
    let crate::NumberExpr::Constant(power) = decoder.captured_number(1)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached animation power",
        ));
    };
    let crate::NumberExpr::Constant(toughness) = decoder.captured_number(2)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached animation toughness",
        ));
    };
    let color = decoder.captured_color(3)?;

    let operations = ability
        .programs
        .continuous
        .iter()
        .map(|id| {
            catalog
                .program(*id)
                .and_then(|program| decode_static_operation(program).ok())
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "attached animation contribution decode",
                ))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let [
        StaticOperation::SetCapturedBasePowerToughness {
            target_capture: 0,
            power_capture: 1,
            toughness_capture: Some(2),
        },
        StaticOperation::ChangeCapturedCardTypes {
            target_capture: 0,
            card_types: [Some(PermanentType::Creature), None, None, None],
            subtype: Some(subtype),
            type_change: CardTypeChangeMode::RetainExisting,
        },
        StaticOperation::SetCapturedColor {
            target_capture: 0,
            color_capture: 3,
        },
        ..,
    ] = operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached animation contribution shape",
        ));
    };
    let subtype = *subtype;
    let keyword = match operations.get(3) {
        Some(StaticOperation::GrantCapturedKeyword {
            target_capture: 0,
            keyword_capture: 4,
        }) if operations.len() == 4 => Some(decoder.captured_keyword(4)?),
        None if operations.len() == 3 => None,
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "attached animation keyword contribution",
            ));
        }
    };
    if *resolution != crate::attached_land_animation::program(power, toughness, color, keyword) {
        return Err(invalid());
    }
    let subtype_tag = catalog
        .registries
        .subtypes
        .id_for(subtype)
        .ok_or_else(invalid)?;
    let enchanted_subtype_tag = catalog
        .registries
        .subtypes
        .id_for(&enchanted_subtype)
        .ok_or_else(invalid)?;

    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Enchanted ");
    output.token(RulesTextToken::Subtype(
        enchanted_subtype_tag,
        TermCase::Canonical,
    ));
    output.text(format!(" becomes a {power}/{toughness} "));
    output.token(RulesTextToken::Color(color, TermCase::Lowercase));
    output.text(" ");
    output.token(RulesTextToken::Subtype(subtype_tag, TermCase::Canonical));
    output.text(" creature");
    if let Some(keyword) = keyword {
        let keyword_tag = catalog
            .registries
            .keywords
            .id_for(keyword.oracle_name())
            .ok_or(RulesTextErrorKind::MissingSemanticToken(
                super::SemanticTokenKind::Keyword,
            ))?;
        output.text(" with ");
        output.token(RulesTextToken::Keyword(keyword_tag, TermCase::Lowercase));
    }
    output.text(" until end of turn. It's still a land.");
    Ok(output.finish())
}

fn enchanted_basic_land_subtype(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
) -> Result<String, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("Aura basic-land attachment");
    let aura = face
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .find(|ability| {
            ability.kind == AbilityKind::Spell && ability.traits.contains(&AbilityTrait::AuraSpell)
        })
        .ok_or_else(invalid)?;
    let [target] = aura.targets.as_slice() else {
        return Err(invalid());
    };
    let TargetPredicate::PermanentSubtypes(subtypes) = &target.predicate else {
        return Err(invalid());
    };
    let [subtype] = subtypes.as_slice() else {
        return Err(invalid());
    };
    let subtype = catalog
        .registries
        .subtypes
        .get(*subtype)
        .map(|entry| entry.external_id.as_str())
        .ok_or_else(invalid)?;
    matches!(
        subtype,
        "Forest" | "Island" | "Mountain" | "Plains" | "Swamp"
    )
    .then(|| subtype.to_owned())
    .ok_or_else(invalid)
}
