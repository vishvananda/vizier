use sha2::{Digest, Sha256};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;

pub(super) fn activation_source_disposition(
    ability: &proto::AbilityDefinition,
) -> Result<vizier_content_magic::ActivationSourceDisposition, ComplianceError> {
    let disposition = proto::ActivationSourceDisposition::try_from(ability.source_disposition)
        .map_err(|_| ComplianceError::invalid("unknown activation source disposition"))?;
    if ability.sacrifices_source
        && !matches!(
            disposition,
            proto::ActivationSourceDisposition::Unspecified
                | proto::ActivationSourceDisposition::None
        )
    {
        return Err(ComplianceError::invalid(
            "use either sacrifices_source or source_disposition, not both",
        ));
    }
    Ok(if ability.sacrifices_source {
        vizier_content_magic::ActivationSourceDisposition::Sacrifice
    } else {
        match disposition {
            proto::ActivationSourceDisposition::Unspecified
            | proto::ActivationSourceDisposition::None => {
                vizier_content_magic::ActivationSourceDisposition::None
            }
            proto::ActivationSourceDisposition::Sacrifice => {
                vizier_content_magic::ActivationSourceDisposition::Sacrifice
            }
            proto::ActivationSourceDisposition::Exile => {
                vizier_content_magic::ActivationSourceDisposition::Exile
            }
        }
    })
}

pub(super) fn composed_activation(
    mana_cost: vizier_content_magic::ManaCostExpr,
    taps_source: bool,
) -> vizier_content_magic::ActivationSpec {
    vizier_content_magic::ActivationSpec {
        loyalty_cost: None,
        mana_cost: Some(mana_cost),
        dynamic_mana_cost: None,
        variable_mana_cost_counter: None,
        variable_mana_cost_value: None,
        taps_source,
        untaps_source: false,
        active_zones: None,
        source_disposition: vizier_content_magic::ActivationSourceDisposition::None,
        source_counter_cost: None,
        mana_ability: false,
        notes_mana_kind_slot: None,
        mana_kind_choices: Vec::new(),
        mana_spend_restrictions: Vec::new(),
        timing: vizier_content_magic::ActivationTiming::Any,
        conditions: Vec::new(),
        graveyard_subtype: None,
        tracking: vizier_content_magic::ActivationTracking::None,
        authority: vizier_content_magic::ActivationAuthority::Controller,
        equip: false,
        resolution_payment: None,
        resolution_object_choice: None,
        resolution_objects: Vec::new(),
    }
}

pub(super) fn composed_activated(
    activation: vizier_content_magic::ActivationSpec,
    targets: Vec<vizier_content_magic::TargetSpec>,
    effects: Vec<vizier_content_magic::EffectSpec>,
    duration: Option<vizier_content_magic::EffectDuration>,
) -> vizier_content_magic::AbilityAst {
    vizier_content_magic::AbilityAst::ActivatedEffects {
        activation,
        additional_costs: Vec::new(),
        targets,
        mode_choice: None,
        effects,
        duration,
    }
}

pub(super) fn composed_mana(
    mana_cost: Option<vizier_content_magic::ManaCostExpr>,
    taps_source: bool,
    sacrifices_source: bool,
    colors: Vec<vizier_content_magic::ManaColor>,
    amount: u32,
    chooses_kind: bool,
) -> vizier_content_magic::AbilityAst {
    let mana_kind_choices = if chooses_kind {
        colors.clone()
    } else {
        Vec::new()
    };
    let amount = usize::try_from(amount).expect("bounded mana amount fits usize");
    let choices = colors
        .into_iter()
        .map(|color| vec![color; amount])
        .collect();
    vizier_content_magic::AbilityAst::ActivatedEffects {
        activation: vizier_content_magic::ActivationSpec {
            loyalty_cost: None,
            mana_cost,
            dynamic_mana_cost: None,
            variable_mana_cost_counter: None,
            variable_mana_cost_value: None,
            taps_source,
            untaps_source: false,
            active_zones: None,
            source_disposition: if sacrifices_source {
                vizier_content_magic::ActivationSourceDisposition::Sacrifice
            } else {
                vizier_content_magic::ActivationSourceDisposition::None
            },
            source_counter_cost: None,
            mana_ability: true,
            notes_mana_kind_slot: None,
            mana_kind_choices,
            mana_spend_restrictions: Vec::new(),
            timing: vizier_content_magic::ActivationTiming::Any,
            conditions: Vec::new(),
            graveyard_subtype: None,
            tracking: vizier_content_magic::ActivationTracking::None,
            authority: vizier_content_magic::ActivationAuthority::Controller,
            equip: false,
            resolution_payment: None,
            resolution_object_choice: None,
            resolution_objects: Vec::new(),
        },
        additional_costs: Vec::new(),
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![vizier_content_magic::EffectSpec::Primitive(
            vizier_content_magic::EffectPrimitive::ProduceResources {
                choices,
                recipient: vizier_content_magic::ResourceRecipient::ActivatingPlayer,
                stored_kind: None,
                dynamic_count: None,
                validation: false,
            },
        )],
        duration: None,
    }
}

pub(super) fn composed_spell(
    targets: Vec<vizier_content_magic::TargetSpec>,
    effects: Vec<vizier_content_magic::EffectSpec>,
    duration: Option<vizier_content_magic::EffectDuration>,
) -> vizier_content_magic::AbilityAst {
    vizier_content_magic::AbilityAst::SpellEffects(vizier_content_magic::SpellEffectSpec {
        additional_costs: Vec::new(),
        targets,
        target_count_cost_increase: None,
        mode_choice: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_payment: None,
        effects,
        duration,
        casting_restriction: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
    })
}

pub(super) fn composed_static(
    effect: vizier_content_magic::EffectSpec,
) -> vizier_content_magic::AbilityAst {
    composed_static_with_zones(effect, vec![vizier_content_magic::AbilityZone::Battlefield])
}

pub(super) fn composed_static_with_zones(
    effect: vizier_content_magic::EffectSpec,
    active_zones: Vec<vizier_content_magic::AbilityZone>,
) -> vizier_content_magic::AbilityAst {
    vizier_content_magic::AbilityAst::StaticEffects {
        active_zones,
        effects: vec![effect],
        duration: Some(vizier_content_magic::EffectDuration::WhileSource),
    }
}

pub(super) fn one_target(
    predicate: vizier_content_magic::TargetSpecPredicate,
) -> vizier_content_magic::TargetSpec {
    vizier_content_magic::TargetSpec {
        count_binding: vizier_content_magic::TargetCountBinding::Fixed,
        minimum: 1,
        maximum: 1,
        predicate,
        distinct: true,
        chooser: vizier_content_magic::TargetChooser::AbilityController,
    }
}

pub(super) fn number_expr_operand(
    value: &proto::Value,
) -> Result<vizier_content_magic::NumberExpr, ComplianceError> {
    match value.kind.as_ref() {
        Some(proto::value::Kind::Integer(value)) => {
            Ok(vizier_content_magic::NumberExpr::Constant(*value))
        }
        Some(proto::value::Kind::RuleKey(value)) if value == "chosen_x" => {
            Ok(vizier_content_magic::NumberExpr::Variable(
                vizier_content_magic::NumberVariable::ChosenX,
            ))
        }
        _ => Err(ComplianceError::invalid(
            "local numeric expression requires an integer or chosen_x",
        )),
    }
}

pub(super) fn nonnegative_number_expr_operand(
    value: &proto::Value,
    label: &str,
) -> Result<vizier_content_magic::NumberExpr, ComplianceError> {
    match number_expr_operand(value)? {
        vizier_content_magic::NumberExpr::Constant(value) if value < 0 => Err(
            ComplianceError::invalid(format!("{label} cannot be negative")),
        ),
        value => Ok(value),
    }
}

pub(super) fn activated_banding_grant(
    mana_cost: vizier_content_magic::ManaCostExpr,
    taps_source: bool,
    operands: &[proto::Value],
) -> Result<vizier_content_magic::AbilityAst, ComplianceError> {
    let [keyword, target, card_type] = operands else {
        return Err(ComplianceError::invalid(
            "local targeted keyword grant requires a keyword, target, and card type",
        ));
    };
    if rule_key_operand(keyword) != Some("banding")
        || rule_key_operand(target) != Some("target")
        || !matches!(
            card_type.kind.as_ref(),
            Some(proto::value::Kind::CardType(card_type)) if card_type == "creature"
        )
    {
        return Err(ComplianceError::invalid(
            "local targeted keyword grant requires banding and a creature target",
        ));
    }
    Ok(composed_activated(
        composed_activation(mana_cost, taps_source),
        vec![one_target(
            vizier_content_magic::TargetSpecPredicate::PermanentTypes(vec![
                vizier_content_magic::PermanentType::Creature,
            ]),
        )],
        vec![vizier_content_magic::EffectSpec::GrantKeyword {
            keyword: vizier_content_magic::GrantedKeyword::Banding,
            recipient: vizier_content_magic::EffectRecipient::Target,
        }],
        Some(vizier_content_magic::EffectDuration::UntilEndOfTurn),
    ))
}

pub(super) fn ability_ordinal(index: usize) -> Result<u32, ComplianceError> {
    u32::try_from(index).map_err(|_| ComplianceError::invalid("too many local abilities"))
}

pub(super) fn integer_operand(value: &proto::Value) -> Result<i64, ComplianceError> {
    let Some(proto::value::Kind::Integer(value)) = value.kind else {
        return Err(ComplianceError::invalid(
            "local operation operand must be an integer",
        ));
    };
    Ok(value)
}

pub(super) fn boolean_operand(value: &proto::Value) -> Result<bool, ComplianceError> {
    let Some(proto::value::Kind::Boolean(value)) = value.kind else {
        return Err(ComplianceError::invalid(
            "local operation operand must be a boolean",
        ));
    };
    Ok(value)
}

pub(super) fn positive_u32_operand(
    value: &proto::Value,
    label: &str,
) -> Result<u32, ComplianceError> {
    let value = integer_operand(value)?;
    u32::try_from(value)
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(|| ComplianceError::invalid(format!("{label} must be a positive u32")))
}

pub(super) fn positive_i64_operand(
    value: &proto::Value,
    label: &str,
) -> Result<i64, ComplianceError> {
    let value = integer_operand(value)?;
    (value > 0)
        .then_some(value)
        .ok_or_else(|| ComplianceError::invalid(format!("{label} must be positive")))
}

pub(super) const fn mana_symbol(kind: proto::ManaKind) -> &'static str {
    match kind {
        proto::ManaKind::White => "W",
        proto::ManaKind::Blue => "U",
        proto::ManaKind::Black => "B",
        proto::ManaKind::Red => "R",
        proto::ManaKind::Green => "G",
        proto::ManaKind::Colorless => "C",
        proto::ManaKind::Snow => "S",
        proto::ManaKind::Variable => "X",
        proto::ManaKind::Generic | proto::ManaKind::Unspecified => "",
    }
}

pub(super) fn local_oracle_id(alias: &str) -> String {
    let hash = Sha256::digest(alias.as_bytes());
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-4{:01x}{:02x}-8{:01x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        hash[0],
        hash[1],
        hash[2],
        hash[3],
        hash[4],
        hash[5],
        hash[6] & 0x0f,
        hash[7],
        hash[8] & 0x0f,
        hash[9],
        hash[10],
        hash[11],
        hash[12],
        hash[13],
        hash[14],
        hash[15]
    )
}

pub(super) fn title_case(value: &str) -> String {
    let mut characters = value.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + characters.as_str()
    })
}

pub(super) fn named_subtype_operand(value: &proto::Value) -> Result<String, ComplianceError> {
    let Some(proto::value::Kind::Subtype(value)) = value.kind.as_ref() else {
        return Err(ComplianceError::invalid(
            "local named subtype selector must be a subtype",
        ));
    };
    let mut characters = value.chars();
    let Some(first) = characters.next() else {
        return Err(ComplianceError::invalid(
            "local named subtype selector cannot be empty",
        ));
    };
    if !first.is_ascii_alphabetic()
        || !characters
            .clone()
            .all(|character| character.is_ascii_alphabetic() || character == '-')
    {
        return Err(ComplianceError::invalid(
            "local named subtype selector must be one alphabetic or hyphenated word",
        ));
    }
    Ok(format!(
        "{}{}",
        first.to_ascii_uppercase(),
        characters.as_str()
    ))
}

pub(super) fn color_symbols(values: &[i32]) -> Result<Option<Vec<String>>, ComplianceError> {
    if values.is_empty() {
        return Ok(None);
    }
    values
        .iter()
        .map(|value| {
            let color = proto::Color::try_from(*value)
                .map_err(|_| ComplianceError::invalid("local card has an unknown color"))?;
            let symbol = match color {
                proto::Color::White => "W",
                proto::Color::Blue => "U",
                proto::Color::Black => "B",
                proto::Color::Red => "R",
                proto::Color::Green => "G",
                proto::Color::Unspecified => {
                    return Err(ComplianceError::invalid("local card color is unspecified"));
                }
            };
            Ok(symbol.to_owned())
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

pub(super) fn keyword_name(value: &str) -> String {
    match value {
        "first_strike" => "First strike".to_owned(),
        "double_strike" => "Double strike".to_owned(),
        "legendary_landwalk" => "Legendary landwalk".to_owned(),
        "nonbasic_landwalk" => "Nonbasic landwalk".to_owned(),
        "snow_landwalk" => "Snow landwalk".to_owned(),
        _ => title_case(value),
    }
}

pub(super) fn rule_key_operand(value: &proto::Value) -> Option<&str> {
    let proto::value::Kind::RuleKey(value) = value.kind.as_ref()? else {
        return None;
    };
    Some(value)
}
