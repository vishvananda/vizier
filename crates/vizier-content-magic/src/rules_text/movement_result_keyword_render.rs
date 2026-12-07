//! Render keyword grants over the committed arrivals of a movement instruction.
use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, DurationKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    Operation, RegionKind, Register, ValueType,
};

use super::{Receipt, TokenBuilder, movement};
use crate::rules_text::{
    RulesTextErrorKind, RulesTextToken, TermCase, decode::append_duration_suffix,
};
use crate::{
    AbilityDefinition, DefinitionCatalog, GrantedKeyword, StaticOperation, decode_static_operation,
};

#[derive(Clone, Copy)]
pub(super) struct Grant {
    target: u16,
    keyword: u16,
}

impl Grant {
    pub(super) fn captures(self) -> [CaptureSpec; 2] {
        [
            CaptureSpec {
                tag: self.target,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            },
            CaptureSpec {
                tag: self.keyword,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ]
    }
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("keyword grant to movement arrivals")
}

pub(super) fn contribution(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Option<Grant>, RulesTextErrorKind> {
    match ability.programs.continuous.as_slice() {
        [] => Ok(None),
        [id] => {
            let program = catalog.program(*id).ok_or_else(invalid)?;
            let StaticOperation::GrantCapturedKeyword {
                target_capture,
                keyword_capture,
            } = decode_static_operation(program).map_err(|_| invalid())?
            else {
                return Err(invalid());
            };
            Ok(Some(Grant {
                target: target_capture,
                keyword: keyword_capture,
            }))
        }
        _ => Err(invalid()),
    }
}

pub(super) fn append(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    operations: &mut &[Operation],
    receipts: &[Receipt],
    grant: Grant,
    ability: Register,
) -> Result<bool, RulesTextErrorKind> {
    let mut input = *operations;
    let Some((
        arrivals,
        movement::Objects::After {
            instruction,
            latest,
            region,
        },
    )) = movement::decode_after(&mut input, receipts)
    else {
        return Ok(false);
    };
    let [
        Operation::ForEach {
            collection,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: body,
        },
        rest @ ..,
    ] = input
    else {
        return Ok(false);
    };
    if *collection != arrivals || item.value_type != ValueType::Object {
        return Err(invalid());
    }
    let (keyword, duration) = decode_body(body, *item, grant, ability).ok_or_else(invalid)?;
    let keyword = catalog
        .registries
        .keywords
        .id_for(keyword.oracle_name())
        .ok_or_else(invalid)?;
    if latest && region.is_none() {
        output.text("They");
    } else if latest {
        output.text("Those cards");
    } else {
        output.text(format!(
            "The cards moved by movement instruction {instruction}"
        ));
    }
    match region {
        Some(RegionKind::Battlefield) => output.text(" still on the battlefield"),
        None => {}
        Some(_) => return Err(invalid()),
    }
    output.text(" gain ");
    output.token(RulesTextToken::Keyword(keyword, TermCase::Lowercase));
    if duration == &DurationKind::Permanent {
        output.text(".");
    } else {
        append_duration_suffix(output, duration)?;
    }
    *operations = rest;
    Ok(true)
}

fn decode_body(
    operations: &[Operation],
    item: Register,
    grant: Grant,
    ability: Register,
) -> Option<(GrantedKeyword, &DurationKind)> {
    let [
        Operation::AsTarget { out: target, input },
        Operation::ConstInt {
            out: value_register,
            value,
        },
        Operation::Capture {
            capture_tag: target_tag,
            value: captured_target,
        },
        Operation::Capture {
            capture_tag: keyword_tag,
            value: captured_keyword,
        },
        Operation::ConstDuration {
            out: duration,
            value: deadline,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = operations
    else {
        return None;
    };
    if *input != item
        || target != captured_target
        || value_register != captured_keyword
        || *target_tag != grant.target
        || *keyword_tag != grant.keyword
        || inputs.as_slice() != [ability, *duration]
    {
        return None;
    }
    Some((GrantedKeyword::from_runtime_tag(*value)?, deadline))
}
