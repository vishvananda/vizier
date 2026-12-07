use super::proto;

pub(in crate::parse) fn ability_definition(
    label: String,
    kind: proto::AbilityKind,
    keywords: Vec<String>,
    operations: Vec<proto::TypedOperation>,
) -> proto::AbilityDefinition {
    proto::AbilityDefinition {
        label,
        kind: kind.into(),
        keywords,
        operations,
        ..proto::AbilityDefinition::default()
    }
}

pub(in crate::parse) fn operation(
    operation_key: &str,
    operands: Vec<proto::Value>,
) -> proto::TypedOperation {
    proto::TypedOperation {
        operation_key: operation_key.to_owned(),
        operands,
    }
}

pub(in crate::parse) fn integer_value(value: i64) -> proto::Value {
    proto::Value {
        kind: Some(proto::value::Kind::Integer(value)),
    }
}

pub(in crate::parse) fn boolean_value(value: bool) -> proto::Value {
    proto::Value {
        kind: Some(proto::value::Kind::Boolean(value)),
    }
}

pub(in crate::parse) fn color_value(color: proto::Color) -> proto::Value {
    proto::Value {
        kind: Some(proto::value::Kind::Color(color.into())),
    }
}

pub(in crate::parse) fn mana_kind_value(kind: proto::ManaKind) -> proto::Value {
    proto::Value {
        kind: Some(proto::value::Kind::ManaKind(kind.into())),
    }
}

pub(in crate::parse) fn keyword_value(keyword: String) -> proto::Value {
    proto::Value {
        kind: Some(proto::value::Kind::Keyword(keyword)),
    }
}

pub(in crate::parse) fn rule_key_value(rule_key: &str) -> proto::Value {
    proto::Value {
        kind: Some(proto::value::Kind::RuleKey(rule_key.to_owned())),
    }
}

pub(in crate::parse) fn card_type_value(card_type: String) -> proto::Value {
    proto::Value {
        kind: Some(proto::value::Kind::CardType(card_type)),
    }
}

pub(in crate::parse) fn subtype_value(subtype: String) -> proto::Value {
    proto::Value {
        kind: Some(proto::value::Kind::Subtype(subtype)),
    }
}
