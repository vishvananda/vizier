use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};

use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};
use vizier_rules::{ActionKind, Operation, ProgramKind, SelectorKind};

fn resolution_program<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a vizier_rules::Program, RulesTextErrorKind> {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "combat-protection resolution program",
        ))
}

fn has_selector(program: &vizier_rules::Program, selector: SelectorKind) -> bool {
    has_operation(&program.operations, |operation| {
        matches!(
            operation,
            Operation::Select {
                selector: actual, ..
            } if *actual == selector
        )
    })
}

fn has_action(program: &vizier_rules::Program, action: ActionKind) -> bool {
    has_operation(
        &program.operations,
        |operation| matches!(operation, Operation::ApplyAction { kind, .. } if *kind == action),
    )
}

fn has_operation(operations: &[Operation], matches: impl Fn(&Operation) -> bool + Copy) -> bool {
    operations.iter().any(|operation| {
        matches(operation)
            || match operation {
                Operation::ForEach { operations, .. } => has_operation(operations, matches),
                Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } => {
                    has_operation(then_operations, matches)
                        || has_operation(else_operations, matches)
                }
                _ => false,
            }
    })
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Spell
        || ability.activation.is_some()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat-participants protection shape",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    let has_tapped_true = program
        .operations
        .iter()
        .any(|operation| matches!(operation, Operation::ConstBool { value: true, .. }));
    let has_controller_untap_duration = has_operation(&program.operations, |operation| {
        matches!(
            operation,
            Operation::ConstDuration {
                value: vizier_rules::CONTROLLER_UNTAP_PLACEHOLDER_DURATION,
                ..
            }
        )
    });
    if program.kind != ProgramKind::Resolution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
        || !has_selector(program, SelectorKind::ObjectsInSetAttacking)
        || !has_selector(program, SelectorKind::ObjectsInSetBlocking)
        || !has_action(program, ActionKind::SetObjectTapped)
        || !has_action(program, ActionKind::CreateCombatDamagePrevention)
        || !has_action(program, ActionKind::RestrictObjectUntap)
        || !has_tapped_true
        || !has_controller_untap_duration
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat-participants protection program",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text(
        "Tap all blocking creatures. Prevent all combat damage that would be dealt this turn. \
         Each attacking creature and each blocking creature doesn't untap during its controller's \
         next untap step.",
    );
    Ok(output.finish())
}
