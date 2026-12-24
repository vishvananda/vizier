use vizier_content_magic::{
    GrantedKeyword, StaticControllerScope, StaticObjectRelation, StaticPermanentSelector,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{color_operand, granted_keyword_operand, permanent_type_operands, subtype_operand};
use crate::ComplianceError;
use crate::content_support::rule_key_operand;

pub(super) fn power_toughness(
    permanent_type: &proto::Value,
    qualifiers: &[proto::Value],
) -> Result<(StaticPermanentSelector, Option<GrantedKeyword>), ComplianceError> {
    let mut selector = StaticPermanentSelector {
        permanent_types: permanent_type_operands(std::slice::from_ref(permanent_type))?,
        type_match: vizier_content_magic::StaticTypeMatch::Any,
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        object_filter: None,
        attacking: false,
        blocking: false,
        object_relation: StaticObjectRelation::Any,
        predicate: None,
    };
    let mut keyword = None;
    let (qualifiers, remainder) = qualifiers.as_chunks::<2>();
    for qualifier in qualifiers {
        apply_qualifier(&mut selector, &mut keyword, qualifier)?;
    }
    if !remainder.is_empty() {
        return Err(ComplianceError::invalid(
            "static selector qualifiers must be key-value pairs",
        ));
    }
    Ok((selector, keyword))
}

fn apply_qualifier(
    selector: &mut StaticPermanentSelector,
    keyword: &mut Option<GrantedKeyword>,
    qualifier: &[proto::Value; 2],
) -> Result<(), ComplianceError> {
    match rule_key_operand(&qualifier[0]) {
        Some("color") if selector.color.is_none() => {
            selector.color = Some(color_operand(&qualifier[1])?);
        }
        Some("controller") if selector.controller == StaticControllerScope::Any => {
            if rule_key_operand(&qualifier[1]) != Some("source_controller") {
                return Err(ComplianceError::invalid(
                    "static controller selector must name source_controller",
                ));
            }
            selector.controller = StaticControllerScope::SourceController;
        }
        Some("tapped") if selector.tapped.is_none() => {
            selector.tapped = Some(boolean(&qualifier[1], "static tapped selector")?);
        }
        Some("attacking") if !selector.attacking => {
            require_true(
                &qualifier[1],
                "static attacking selector",
                "require attacking",
            )?;
            selector.attacking = true;
        }
        Some("source_only") if selector.object_relation == StaticObjectRelation::Any => {
            require_true(
                &qualifier[1],
                "static source-only selector",
                "require the source",
            )?;
            selector.object_relation = StaticObjectRelation::Source;
        }
        Some("subtype") if selector.subtypes.is_empty() => {
            selector.subtypes.push(subtype_operand(&qualifier[1])?);
        }
        Some("supertype") if selector.supertype.is_none() => {
            selector.supertype = match rule_key_operand(&qualifier[1]) {
                Some("legendary") => Some(vizier_content_magic::Supertype::Legendary),
                Some("snow") => Some(vizier_content_magic::Supertype::Snow),
                _ => return Err(ComplianceError::invalid("unsupported static supertype")),
            };
        }
        Some("exclude_source") if selector.object_relation == StaticObjectRelation::Any => {
            require_true(
                &qualifier[1],
                "static exclude-source selector",
                "exclude the source",
            )?;
            selector.object_relation = StaticObjectRelation::OtherThanSource;
        }
        Some("attached_to_source") if selector.object_relation == StaticObjectRelation::Any => {
            require_true(
                &qualifier[1],
                "static attachment selector",
                "require the attached object",
            )?;
            selector.object_relation = StaticObjectRelation::AttachedToSource;
        }
        Some("grant_keyword") if keyword.is_none() => {
            *keyword = Some(granted_keyword_operand(&qualifier[1])?);
        }
        _ => {
            return Err(ComplianceError::invalid(
                "duplicate or unknown static selector qualifier",
            ));
        }
    }
    Ok(())
}

fn boolean(value: &proto::Value, label: &str) -> Result<bool, ComplianceError> {
    let Some(proto::value::Kind::Boolean(value)) = value.kind else {
        return Err(ComplianceError::invalid(format!("{label} must be boolean")));
    };
    Ok(value)
}

fn require_true(
    value: &proto::Value,
    label: &str,
    requirement: &str,
) -> Result<(), ComplianceError> {
    if !boolean(value, label)? {
        return Err(ComplianceError::invalid(format!(
            "{label} must {requirement}"
        )));
    }
    Ok(())
}
