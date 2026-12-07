use super::super::{
    ComplianceError, Statement, assignment, boolean, children, color_list, invalid_at,
    parse_mana_cost, proto, single_integer, single_string, word_list,
};
use super::{ability_definition, card_type_value, integer_value, keyword_value, operation};
use crate::parse::abilities::subtype_value;

struct TokenFields {
    mana_cost: Option<proto::ManaCost>,
    taps_source: Option<bool>,
    operands: Vec<proto::Value>,
}

pub(super) fn parse_activated(
    ability: &Statement,
    ordinal: usize,
) -> Result<proto::AbilityDefinition, ComplianceError> {
    let fields = parse_fields(ability)?;
    let mut definition = ability_definition(
        format!("activated_{ordinal}"),
        proto::AbilityKind::Activated,
        Vec::new(),
        vec![operation("create_token", fields.operands)],
    );
    definition.activation_mana_cost = fields.mana_cost;
    definition.taps_source = fields.taps_source.unwrap_or(false);
    Ok(definition)
}

pub(super) fn parse_spell(
    ability: &Statement,
    ordinal: usize,
) -> Result<proto::AbilityDefinition, ComplianceError> {
    let fields = parse_fields(ability)?;
    if fields.mana_cost.is_some() || fields.taps_source.is_some() {
        return Err(invalid_at(
            &ability.span,
            "spell token creation has no activation cost",
        ));
    }
    Ok(ability_definition(
        format!("spell_{ordinal}"),
        proto::AbilityKind::Spell,
        Vec::new(),
        vec![operation("create_token", fields.operands)],
    ))
}

pub(super) fn parse_source_death_immediate(
    ability: &Statement,
    ordinal: usize,
) -> Result<proto::AbilityDefinition, ComplianceError> {
    let fields = parse_fields(ability)?;
    if fields.mana_cost.is_some() || fields.taps_source.is_some() {
        return Err(invalid_at(
            &ability.span,
            "death trigger token creation has no activation cost",
        ));
    }
    Ok(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation("source_dies_create_token", fields.operands)],
    ))
}

pub(super) fn parse_source_death(
    ability: &Statement,
    ordinal: usize,
) -> Result<proto::AbilityDefinition, ComplianceError> {
    let fields = parse_fields(ability)?;
    if fields.mana_cost.is_some() || fields.taps_source.is_some() {
        return Err(invalid_at(
            &ability.span,
            "scheduled source-death token creation cannot have activation fields",
        ));
    }
    Ok(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "source_dies_schedule_token_next_end_step",
            fields.operands,
        )],
    ))
}

fn parse_fields(ability: &Statement) -> Result<TokenFields, ComplianceError> {
    let mut mana_cost = None;
    let mut taps_source = None;
    let mut count = None;
    let mut name = None;
    let mut colors = None;
    let mut card_types = None;
    let mut subtypes = None;
    let mut power = None;
    let mut toughness = None;
    let mut keywords = None;
    let mut predefined = None;
    for field in children(ability)? {
        let (field_name, values) = assignment(field)?;
        match field_name {
            "mana_cost" if mana_cost.is_none() => {
                mana_cost = Some(parse_mana_cost(values, field)?);
            }
            "taps_source" if taps_source.is_none() => {
                taps_source = Some(boolean(values, field)?);
            }
            "count" if count.is_none() => count = Some(single_integer(values, field)?),
            "name" if name.is_none() => name = Some(single_string(values, field)?.to_owned()),
            "colors" if colors.is_none() => colors = Some(color_list(values, field)?),
            "types" if card_types.is_none() => card_types = Some(word_list(values, field)?),
            "subtypes" if subtypes.is_none() => subtypes = Some(word_list(values, field)?),
            "power" if power.is_none() => power = Some(single_integer(values, field)?),
            "toughness" if toughness.is_none() => {
                toughness = Some(single_integer(values, field)?);
            }
            "keywords" if keywords.is_none() => keywords = Some(word_list(values, field)?),
            "predefined" if predefined.is_none() => {
                predefined = Some(single_string(values, field)?.to_owned());
            }
            _ => {
                return Err(invalid_at(
                    &field.span,
                    "duplicate or unknown create-token field",
                ));
            }
        }
    }
    let count = count
        .filter(|count| *count > 0)
        .ok_or_else(|| invalid_at(&ability.span, "create-token count must be positive"))?;
    let name = name
        .filter(|name| !name.is_empty())
        .ok_or_else(|| invalid_at(&ability.span, "create-token name is required"))?;
    let card_types = card_types
        .filter(|types| !types.is_empty())
        .ok_or_else(|| invalid_at(&ability.span, "create-token types are required"))?;
    Ok(TokenFields {
        mana_cost,
        taps_source,
        operands: vec![
            integer_value(count),
            definition_value(name),
            list_value(
                colors
                    .unwrap_or_default()
                    .into_iter()
                    .map(color_value)
                    .collect(),
            ),
            list_value(card_types.into_iter().map(card_type_value).collect()),
            list_value(
                subtypes
                    .unwrap_or_default()
                    .into_iter()
                    .map(subtype_value)
                    .collect(),
            ),
            optional_integer_value(power),
            optional_integer_value(toughness),
            list_value(
                keywords
                    .unwrap_or_default()
                    .into_iter()
                    .map(keyword_value)
                    .collect(),
            ),
        ]
        .into_iter()
        .chain(predefined.map(definition_value))
        .collect(),
    })
}

fn color_value(color: i32) -> proto::Value {
    proto::Value {
        kind: Some(proto::value::Kind::Color(color)),
    }
}

fn definition_value(name: String) -> proto::Value {
    proto::Value {
        kind: Some(proto::value::Kind::Definition(proto::DefinitionRef {
            kind: Some(proto::definition_ref::Kind::OracleName(name)),
        })),
    }
}

fn list_value(values: Vec<proto::Value>) -> proto::Value {
    proto::Value {
        kind: Some(proto::value::Kind::List(proto::ValueList {
            values,
            ordered: false,
        })),
    }
}

fn optional_integer_value(value: Option<i64>) -> proto::Value {
    list_value(value.into_iter().map(integer_value).collect())
}
