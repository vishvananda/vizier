//! Source-blind rendering for the typed connive action.

use vizier_rules::{ActionKind, Operation, QueryKind, ValueType};

use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TargetPredicate};

use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one conniving creature target",
        ));
    };
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::InvalidProgramShape("registered creature type"),
    )?;
    if target.minimum != 1
        || target.maximum != 1
        || target.predicate != TargetPredicate::PermanentTypes(vec![creature])
    {
        return Err(RulesTextErrorKind::InvalidProgramShape("creature target"));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "connive resolution",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let [creature, player, count] = decoder.unique_action(ActionKind::Connive)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape("connive operands"));
    };
    if program.parameters.as_slice() != [*creature]
        || creature.value_type != ValueType::Target
        || !program.operations.iter().any(|operation| {
            matches!(operation,
                Operation::Query { out, kind: QueryKind::TargetController, inputs }
                    if out == player && inputs.as_slice() == [*creature]
            )
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "conniving creature controller",
        ));
    }
    let count = decoder.integer(*count)?;
    if count <= 0 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "positive connive count",
        ));
    }
    let mut text = TokenBuilder::default();
    text.text("Target creature connives");
    if count != 1 {
        text.text(format!(" {count}"));
    }
    text.text(".");
    Ok(text.finish())
}

pub(super) fn render_plan(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "X connive target group",
        ));
    };
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::InvalidProgramShape("registered creature type"),
    )?;
    if target.minimum != 0
        || target.maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || target.predicate != TargetPredicate::SourceControllerPermanentTypes(vec![creature])
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controlled creature target group",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "X connive resolution",
        ))?;
    if !matches!(program.operations.as_slice(), [
        Operation::Select { selector: vizier_rules::SelectorKind::LegalTargets, .. },
        Operation::ConstInt { value: 1, .. },
        Operation::ForEach { operations, .. },
        Operation::ApplyAction { kind: ActionKind::SubsetPhaseOut, .. },
        Operation::Return,
    ] if matches!(operations.as_slice(), [
        Operation::Query { kind: QueryKind::TargetController, .. },
        Operation::ApplyAction { kind: ActionKind::Connive, .. },
    ])) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "X connive then optional phase out",
        ));
    }
    let mut text = TokenBuilder::default();
    text.text("Each of X target creatures you control connive. You may have any number of them phase out.");
    Ok(text.finish())
}
