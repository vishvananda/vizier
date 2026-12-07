//! Source-blind rendering of a targeted goad action.

use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerEventKind};
use vizier_rules::{ActionKind, CapturedRuleKind, Operation};

use super::fragments::{TokenBuilder, target_phrase};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render_target(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "goad creature target",
        ));
    };
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("goad program"))?;
    if !program.operations.iter().any(|op| {
        matches!(
            op,
            Operation::ConstCapturedRule {
                value: CapturedRuleKind::Goad,
                ..
            }
        )
    }) || !program.operations.iter().any(|op| match op {
        Operation::ApplyAction {
            kind: ActionKind::CreateRuleEffect,
            ..
        } => true,
        Operation::If {
            then_operations: nested,
            ..
        }
        | Operation::ForEach {
            operations: nested, ..
        } => nested.iter().any(|nested| {
            matches!(
                nested,
                Operation::ApplyAction {
                    kind: ActionKind::CreateRuleEffect,
                    ..
                }
            )
        }),
        _ => false,
    }) {
        return Err(RulesTextErrorKind::InvalidProgramShape("goad typed action"));
    }
    let mut output = TokenBuilder::default();
    match ability.trigger.as_ref().map(|trigger| trigger.event) {
        Some(TriggerEventKind::AttackersDeclared) => {
            output.text("Whenever this creature attacks, goad target ");
        }
        Some(TriggerEventKind::ZoneChange) => {
            output.text("When this creature enters, you may goad target ");
        }
        None if target.minimum == 0 && target.maximum == 1 => output.text("Goad up to one target "),
        None if target.minimum == 1 && target.maximum == 1 => output.text("Goad target "),
        _ => return Err(RulesTextErrorKind::InvalidProgramShape("goad trigger")),
    }
    output.extend(target_phrase(catalog, target)?);
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_other_creatures(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if !ability.targets.is_empty() || ability.trigger.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape("mass goad targets"));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("mass goad program"))?;
    let has_goad = program.operations.iter().any(|op| {
        matches!(
            op,
            Operation::ConstCapturedRule {
                value: CapturedRuleKind::Goad,
                ..
            }
        )
    });
    let has_creatures = program.operations.iter().any(|op| {
        matches!(
            op,
            Operation::Select {
                selector: vizier_rules::SelectorKind::ObjectsInRegionByCardType,
                ..
            }
        )
    });
    let has_opponents = program.operations.iter().any(|op| {
        matches!(op,
            Operation::ForEach { operations, .. } if operations.iter().any(|inner| matches!(inner,
                Operation::Query { kind: vizier_rules::QueryKind::PlayersAreOpponents, .. }
            ))
        )
    });
    if !has_goad || !has_creatures || !has_opponents {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "mass goad typed operands",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Goad all creatures you don't control.");
    Ok(output.finish())
}

pub(super) fn render_goad_and_restrict_blocks(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape("goad group target"));
    };
    if target.minimum != 0 || target.maximum != 3 || ability.trigger.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape("goad group bounds"));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "goad group program",
        ))?;
    for rule in [CapturedRuleKind::CantBlock, CapturedRuleKind::Goad] {
        if !program.operations.iter().any(|op| {
            matches!(op,
                Operation::ConstCapturedRule { value, .. } if *value == rule
            )
        }) {
            return Err(RulesTextErrorKind::InvalidProgramShape("goad group rules"));
        }
    }
    let mut output = TokenBuilder::default();
    output.text("Up to three target creatures can't block this turn. Goad them.");
    Ok(output.finish())
}
