use vizier_rules::{
    ActionKind, ObjectSetZoneChangeMode, Operation, Program, ProgramKind, ProposalKind,
    SelectorKind,
};

use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TargetPredicate};

use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render_reveal_and_discard_nonlands(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one hand-discard player target",
        ));
    };
    if target.predicate != TargetPredicate::Player || ability.activation.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "targeted hand-discard shape",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    let [player] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "targeted hand-discard parameter",
        ));
    };
    let decoder = ProgramDecoder::new(program)?;
    let [discarded, mode] = decoder.unique_action(ActionKind::ObjectSetZoneChange)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "hand-discard action",
        ));
    };
    let [revealed, _viewers] = decoder.unique_proposal(ProposalKind::Reveal)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape("whole-hand reveal"));
    };
    let has_filter = program.operations.iter().any(|operation| {
        matches!(operation, Operation::Select {
            out, selector: SelectorKind::ObjectsInSetWithoutCardType, inputs, ..
        } if out == discarded && inputs.first() == Some(revealed))
    });
    if program.kind != ProgramKind::Resolution
        || player.value_type != vizier_rules::ValueType::Player
        || !has_filter
        || decoder.integer(*mode)? != i64::from(ObjectSetZoneChangeMode::Discard.tag())
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "targeted hand-discard program",
        ));
    }
    decoder.require_validated_target(*player)?;
    let mut output = TokenBuilder::default();
    output.text("Target player reveals their hand and discards all nonland cards.");
    Ok(output.finish())
}

pub(super) fn render_exile_object_set_controller_draw(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if !ability.targets.is_empty() || ability.activation.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "white-creature exile spell shape",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    let has_creatures = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Select {
                selector: SelectorKind::ObjectsInRegionByCardType,
                ..
            }
        )
    });
    let has_white = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Select {
                selector: SelectorKind::ObjectsInSetWithColor,
                ..
            }
        )
    });
    let decoder = ProgramDecoder::new(program)?;
    let [_, mode] = decoder.action(ActionKind::ObjectSetZoneChange)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "white-creature exile action",
        ));
    };
    if program.kind != ProgramKind::Resolution
        || !program.parameters.is_empty()
        || !has_creatures
        || !has_white
        || decoder.integer(*mode)? != i64::from(ObjectSetZoneChangeMode::ExileAndDraw.tag())
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "white-creature exile program",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Exile all white creatures. For each creature exiled this way, its controller draws a card.");
    Ok(output.finish())
}

fn resolution_program<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a Program, RulesTextErrorKind> {
    let id = ability
        .programs
        .resolution
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "resolution program",
        ))?;
    catalog
        .program(id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "resolution program",
        ))
}
