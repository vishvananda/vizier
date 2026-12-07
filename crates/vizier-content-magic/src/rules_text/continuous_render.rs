use vizier_rules::{DurationKind, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, GrantedKeyword, StaticOperation,
    decode_static_operation,
};

use super::decode::ProgramDecoder;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, append_power_toughness_modifier,
    effect_recipient, target_phrase,
};
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render_set_color(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one color-changing target group",
        ));
    };
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one color-changing contribution",
        ));
    };
    let continuous =
        catalog
            .program(*continuous_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered color contribution",
            ))?;
    let StaticOperation::SetCapturedColor {
        target_capture,
        color_capture,
    } = decode_static_operation(continuous).map_err(|_| {
        RulesTextErrorKind::InvalidProgramShape("typed captured color contribution")
    })?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured color contribution",
        ));
    };
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered color resolution program",
        ))?;
    let decoder = ProgramDecoder::new(resolution)?;
    decoder.require_continuous_effect(&DurationKind::Permanent)?;
    decoder.require_continuous_target_capture(ability, target_capture)?;
    decoder.require_capture(color_capture, ValueType::Int)?;
    let color = decoder.captured_color(color_capture)?;

    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" becomes ");
    output.token(RulesTextToken::Color(color, TermCase::Lowercase));
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn decode_keyword_grant(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(crate::KeywordAbilityId, DurationKind), RulesTextErrorKind> {
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one keyword contribution",
        ));
    };
    let continuous =
        catalog
            .program(*continuous_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered keyword contribution",
            ))?;
    let operation = decode_static_operation(continuous)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("typed keyword contribution"))?;
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered keyword resolution program",
        ))?;
    let decoder = ProgramDecoder::new(resolution)?;
    let duration = decoder.continuous_effect_duration()?;
    let (target_capture, keyword) = match operation {
        StaticOperation::GrantKeyword {
            target_capture,
            keyword,
        } => (target_capture, keyword),
        StaticOperation::GrantCapturedKeyword {
            target_capture,
            keyword_capture,
        } => (target_capture, decoder.captured_keyword(keyword_capture)?),
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "captured keyword contribution",
            ));
        }
    };
    decoder.require_continuous_target_capture(ability, target_capture)?;
    let keyword = catalog
        .registries
        .keywords
        .id_for(keyword.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::Keyword,
        ))?;
    Ok((keyword, duration))
}

pub(super) fn render_grant_keyword(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (keyword, duration) = decode_keyword_grant(catalog, ability)?;
    let mut output = TokenBuilder::default();
    if let Some(trigger) = &ability.trigger {
        super::trigger_render::append_source_controller_step_prefix(
            &mut output,
            catalog,
            face,
            ability,
            trigger,
        )?;
        output.text(", ");
    } else if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.extend(super::fragments::effect_recipient(
        catalog,
        face,
        ability,
        ability.trigger.is_none(),
    )?);
    output.text(" gains ");
    output.token(RulesTextToken::Keyword(keyword, TermCase::Lowercase));
    super::decode::append_duration_suffix(&mut output, &duration)?;
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

/// Two constant keyword contributions must refer to the same locked target.
pub(super) fn render_grant_keyword_pair(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("paired keyword contribution");
    let [first, second] = ability.programs.continuous.as_slice() else {
        return Err(invalid());
    };
    let decode = |id| {
        let program = catalog.program(id).ok_or_else(invalid)?;
        match decode_static_operation(program).map_err(|_| invalid())? {
            StaticOperation::GrantKeyword {
                target_capture,
                keyword,
            } => Ok((target_capture, keyword)),
            _ => Err(invalid()),
        }
    };
    let (first_target, first_keyword) = decode(*first)?;
    let (second_target, second_keyword) = decode(*second)?;
    if first_target != second_target || first_keyword == second_keyword {
        return Err(invalid());
    }
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let decoder = ProgramDecoder::new(resolution)?;
    decoder.require_continuous_target_capture(ability, first_target)?;
    decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    let duration = decoder.continuous_effect_duration()?;
    let keyword = |value: crate::GrantedKeyword| {
        catalog
            .registries
            .keywords
            .id_for(value.oracle_name())
            .ok_or(RulesTextErrorKind::MissingSemanticToken(
                super::SemanticTokenKind::Keyword,
            ))
    };
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.extend(super::fragments::effect_recipient(
        catalog, face, ability, true,
    )?);
    output.text(" gains ");
    output.token(RulesTextToken::Keyword(
        keyword(first_keyword)?,
        TermCase::Lowercase,
    ));
    output.text(" and ");
    output.token(RulesTextToken::Keyword(
        keyword(second_keyword)?,
        TermCase::Lowercase,
    ));
    super::decode::append_duration_suffix(&mut output, &duration)?;
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_no_defender(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one no-defender contribution",
        ));
    };
    let StaticOperation::CanAttackAsThoughNoDefenderForTarget { target_capture } =
        decode_static_operation(catalog.program(*continuous_id).ok_or(
            RulesTextErrorKind::InvalidProgramShape("registered no-defender contribution"),
        )?)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("no-defender contribution"))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured no-defender contribution",
        ));
    };
    let decoder = ProgramDecoder::new(
        ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered no-defender resolution",
            ))?,
    )?;
    decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    decoder.require_capture(target_capture, ValueType::Object)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.extend(super::fragments::object_subject(catalog, face, true));
    output.text(" can attack this turn as though it didn't have defender.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_remove_banding_abilities(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("bands-with-other removal set");
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let decoder = ProgramDecoder::new(resolution)?;
    decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    decoder.require_capture(0, ValueType::Target)?;
    let keywords = ability
        .programs
        .continuous
        .iter()
        .map(|id| {
            let program = catalog.program(*id).ok_or_else(invalid)?;
            let StaticOperation::RemoveCapturedKeywordFromTarget {
                target_capture,
                keyword_capture,
            } = decode_static_operation(program).map_err(|_| invalid())?
            else {
                return Err(invalid());
            };
            if target_capture != 0 {
                return Err(invalid());
            }
            decoder.require_capture(keyword_capture, ValueType::Int)?;
            decoder.captured_keyword(keyword_capture)
        })
        .collect::<Result<Vec<_>, _>>()?;
    if !matches!(
        keywords.as_slice(),
        [
            GrantedKeyword::BandsWithOther,
            GrantedKeyword::BandsWithOtherLegendary
        ] | [
            GrantedKeyword::Banding,
            GrantedKeyword::BandsWithOther,
            GrantedKeyword::BandsWithOtherLegendary
        ]
    ) {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.extend(effect_recipient(catalog, face, ability, true)?);
    output.text(if keywords.len() == 3 {
        " loses banding and all \"bands with other\" abilities until end of turn."
    } else {
        " loses all \"bands with other\" abilities until end of turn."
    });
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_remove_keyword(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one keyword-removal contribution",
        ));
    };
    let continuous =
        catalog
            .program(*continuous_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered keyword-removal contribution",
            ))?;
    let StaticOperation::RemoveCapturedKeywordFromTarget {
        target_capture,
        keyword_capture,
    } = decode_static_operation(continuous).map_err(|_| {
        RulesTextErrorKind::InvalidProgramShape("typed keyword-removal contribution")
    })?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured keyword-removal contribution",
        ));
    };
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered keyword-removal resolution program",
        ))?;
    let decoder = ProgramDecoder::new(resolution)?;
    decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    decoder.require_continuous_target_capture(ability, target_capture)?;
    let removed_keyword = decoder.captured_keyword(keyword_capture)?;
    if removed_keyword == GrantedKeyword::BandsWithOther {
        let mut output = TokenBuilder::default();
        output.extend(ability_activation_prefix(catalog, face, ability)?);
        output.extend(effect_recipient(catalog, face, ability, true)?);
        output.text(" loses all \"bands with other\" abilities until end of turn.");
        if let Some(activation) = &ability.activation {
            output.extend(activation_suffix(catalog, face, activation));
        }
        return Ok(output.finish());
    }
    let keyword = catalog
        .registries
        .keywords
        .id_for(removed_keyword.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::Keyword,
        ))?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.extend(effect_recipient(catalog, face, ability, true)?);
    output.text(" loses ");
    output.token(RulesTextToken::Keyword(keyword, TermCase::Lowercase));
    output.text(" until end of turn.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_pump_and_grant_keyword(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [pump_id, keyword_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "pump and keyword contributions",
        ));
    };
    let pump = catalog
        .program(*pump_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered pump contribution",
        ))?;
    let StaticOperation::ModifyCapturedPowerToughness {
        target_capture,
        power_capture,
        toughness_capture,
    } = decode_static_operation(pump)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("typed captured pump contribution"))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured power and toughness contribution",
        ));
    };
    let keyword = catalog
        .program(*keyword_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered keyword contribution",
        ))?;
    let StaticOperation::GrantCapturedKeyword {
        target_capture: keyword_target_capture,
        keyword_capture,
    } = decode_static_operation(keyword)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("typed keyword contribution"))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured keyword contribution",
        ));
    };
    if target_capture != keyword_target_capture {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "matching pump and keyword targets",
        ));
    }
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered combined resolution program",
        ))?;
    let decoder = ProgramDecoder::new(resolution)?;
    decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    decoder.require_continuous_target_capture(ability, target_capture)?;
    let power = decoder.captured_number(power_capture)?;
    let toughness = decoder.captured_number(toughness_capture)?;
    let keyword = decoder.captured_keyword(keyword_capture)?;
    let keyword = catalog
        .registries
        .keywords
        .id_for(keyword.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::Keyword,
        ))?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.extend(effect_recipient(catalog, face, ability, true)?);
    output.text(" gets ");
    append_power_toughness_modifier(&mut output, power, toughness);
    output.text(" and gains ");
    output.token(RulesTextToken::Keyword(keyword, TermCase::Lowercase));
    output.text(" until end of turn.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
