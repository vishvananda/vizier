use vizier_rules::{Operation, ProgramKind, ProposalKind, QueryKind, ValueType};

use crate::{AbilityDefinition, AbilityKind, DefinitionCatalog};

pub(super) fn valid_stage(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    if ability.resolution_subgame.is_none() {
        return true;
    }
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    ability.kind == AbilityKind::Spell
        && ability.activation.is_none()
        && ability.trigger.is_none()
        && ability.link.is_none()
        && ability.targets.is_empty()
        && ability.mode_choice.is_none()
        && ability.captures.is_empty()
        && ability.resolution_payment.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_object_choice.is_none()
        && ability.resolution_number_choice.is_none()
        && ability.resolution_objects.is_empty()
        && ability.resolution_mana_spend_restrictions.is_empty()
        && ability.programs.condition.is_none()
        && ability.programs.continuous.is_empty()
        && ability.programs.replacement.is_none()
        && program.kind == ProgramKind::Resolution
        && program.captures.is_empty()
        && program
            .parameters
            .iter()
            .map(|p| p.value_type)
            .eq([ValueType::PlayerSet])
        && pure_aftermath(&program.operations)
}

// The first resumable contract evaluates pure arithmetic against restored state
// and commits life-change proposals. Further choice/action stages need an
// explicit continuation contract before the loader can accept them.
fn pure_aftermath(operations: &[Operation]) -> bool {
    operations.iter().all(|operation| match operation {
        Operation::Query {
            kind: QueryKind::PlayerLifeTotal,
            ..
        }
        | Operation::ConstInt { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::IntegerFunction { .. }
        | Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            ..
        }
        | Operation::Return => true,
        Operation::ForEach { operations, .. } => pure_aftermath(operations),
        _ => false,
    })
}
