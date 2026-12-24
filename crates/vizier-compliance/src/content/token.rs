use vizier_content_magic::{AbilityAst, EffectSpec, ManaCostExpr};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{
    ComplianceError, color_operand, granted_keyword_operand, integer_operand,
    permanent_type_operands, positive_u32_operand, title_case,
};
use crate::content_support::{composed_activated, composed_activation};

pub(super) fn activated(
    mana_cost: ManaCostExpr,
    taps_source: bool,
    operands: &[proto::Value],
) -> Result<AbilityAst, ComplianceError> {
    let token = spec(operands)?;
    Ok(composed_activated(
        composed_activation(mana_cost, taps_source),
        Vec::new(),
        vec![EffectSpec::CreateToken {
            count: vizier_content_magic::ResolutionNumberExpression::Constant(i64::from(token.0)),
            token: token.1,
        }],
        None,
    ))
}

pub(super) fn spell(operands: &[proto::Value]) -> Result<AbilityAst, ComplianceError> {
    let (count, token) = spec(operands)?;
    Ok(super::spell_without_targets(vec![
        EffectSpec::CreateToken {
            count: vizier_content_magic::ResolutionNumberExpression::Constant(i64::from(count)),
            token,
        },
    ]))
}

pub(super) fn source_death_immediate(
    operands: &[proto::Value],
) -> Result<AbilityAst, ComplianceError> {
    let (count, token) = spec(operands)?;
    Ok(super::trigger::source_death_trigger_ast(
        EffectSpec::CreateToken {
            count: vizier_content_magic::ResolutionNumberExpression::Constant(i64::from(count)),
            token,
        },
    ))
}

pub(super) fn spec(
    operands: &[proto::Value],
) -> Result<(u32, vizier_content_magic::TokenSpec), ComplianceError> {
    let (operands, predefined) = match operands {
        [fields @ .., predefined] if fields.len() == 8 => (fields, Some(name_operand(predefined)?)),
        fields => (fields, None),
    };
    let [
        count,
        name,
        colors,
        card_types,
        subtypes,
        power,
        toughness,
        keywords,
    ] = operands
    else {
        return Err(ComplianceError::invalid(
            "local create-token operation has an invalid shape",
        ));
    };
    let name = name_operand(name)?;
    let colors = list_operand(colors, "token colors")?
        .iter()
        .map(color_operand)
        .collect::<Result<Vec<_>, _>>()?;
    let permanent_types = permanent_type_operands(list_operand(card_types, "token card types")?)?;
    let subtypes = list_operand(subtypes, "token subtypes")?
        .iter()
        .map(subtype_operand)
        .collect::<Result<Vec<_>, _>>()?;
    let power = optional_integer_operand(power, "token power")?;
    let toughness = optional_integer_operand(toughness, "token toughness")?;
    let (power, toughness) = match (power, toughness) {
        (Some(power), Some(toughness)) => (power, toughness),
        (None, None)
            if !permanent_types.contains(&vizier_content_magic::PermanentType::Creature) =>
        {
            (0, 0)
        }
        _ => {
            return Err(ComplianceError::invalid(
                "creature token power and toughness must both be present",
            ));
        }
    };
    let keywords = list_operand(keywords, "token keywords")?
        .iter()
        .map(granted_keyword_operand)
        .collect::<Result<Vec<_>, _>>()?;
    let token = vizier_content_magic::TokenSpec {
        mana_cost: None,
        entry_mode: vizier_content_magic::TokenEntryMode::Standard,
        transform_into: None,
        name,
        copy_target: false,
        colors,
        supertypes: Vec::new(),
        permanent_types,
        subtypes,
        power,
        toughness,
        loyalty: None,
        keywords,
        abilities: Vec::new(),
        abilities_as_sentence: false,
        ability_identities: std::collections::BTreeMap::default(),
        self_reference_is_creature: false,
        copy_changes: Vec::new(),
        named_card: false,
        size_at_creation: [false; 2],
    };
    let token = if let Some(phrase) = predefined {
        let canonical = vizier_content_magic::predefined_token(&token.name)
            .ok_or_else(|| ComplianceError::invalid("unknown predefined token phrase"))?;
        let suffix = if canonical.subtypes.iter().any(|subtype| subtype == "Role") {
            " Role token"
        } else {
            " token"
        };
        if phrase.strip_suffix(suffix) != Some(canonical.name.as_str()) {
            return Err(ComplianceError::invalid(
                "predefined token name disagrees with its phrase",
            ));
        }
        if canonical.colors != token.colors
            || canonical.permanent_types != token.permanent_types
            || canonical.subtypes != token.subtypes
            || canonical.keywords != token.keywords
            || canonical.power != token.power
            || canonical.toughness != token.toughness
        {
            return Err(ComplianceError::invalid(
                "predefined token characteristics disagree with its phrase",
            ));
        }
        canonical
    } else {
        token
    };
    Ok((positive_u32_operand(count, "local token count")?, token))
}

fn list_operand<'a>(
    value: &'a proto::Value,
    field: &str,
) -> Result<&'a [proto::Value], ComplianceError> {
    let Some(proto::value::Kind::List(values)) = value.kind.as_ref() else {
        return Err(ComplianceError::invalid(format!(
            "local {field} must be a typed list"
        )));
    };
    Ok(&values.values)
}

fn name_operand(value: &proto::Value) -> Result<String, ComplianceError> {
    let Some(proto::value::Kind::Definition(proto::DefinitionRef {
        kind: Some(proto::definition_ref::Kind::OracleName(name)),
    })) = value.kind.as_ref()
    else {
        return Err(ComplianceError::invalid(
            "local token name must be a named definition",
        ));
    };
    if name.is_empty() {
        return Err(ComplianceError::invalid("local token name cannot be empty"));
    }
    Ok(name.clone())
}

fn subtype_operand(value: &proto::Value) -> Result<String, ComplianceError> {
    let Some(proto::value::Kind::Subtype(value)) = value.kind.as_ref() else {
        return Err(ComplianceError::invalid(
            "local token subtype must be a subtype",
        ));
    };
    if value.is_empty() {
        return Err(ComplianceError::invalid(
            "local token subtype cannot be empty",
        ));
    }
    Ok(title_case(value))
}

fn optional_integer_operand(
    value: &proto::Value,
    field: &str,
) -> Result<Option<i64>, ComplianceError> {
    match list_operand(value, field)? {
        [] => Ok(None),
        [value] => integer_operand(value).map(Some),
        _ => Err(ComplianceError::invalid(format!(
            "local {field} must contain at most one integer"
        ))),
    }
}
