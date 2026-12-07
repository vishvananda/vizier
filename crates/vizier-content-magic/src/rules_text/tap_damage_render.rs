use vizier_rules::{ActionKind, Operation, ProposalKind, QueryKind};

use crate::{AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, DefinitionCatalog};

use super::fragments::TokenBuilder;
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use super::trigger_dynamic_render::resolution_program;
use crate::{NumberExpr, NumberVariable};

pub(super) fn render_tap_targets_then_damage_flying(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Spell
        || ability.activation.is_some()
        || ability.targets.len() != 1
        || !ability.traits.contains(&AbilityTrait::TargetsEqualChosenX)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-set tap and flying damage spell",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    let has_tap = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ForEach { operations, .. }
                if operations.iter().any(|operation| matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::SetObjectTapped,
                        ..
                    }
                ))
        )
    });
    let has_flying_query = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ForEach { operations, .. }
                if operations.iter().any(|operation| matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::TargetHasKeyword,
                        ..
                    }
                ))
        )
    });
    let has_damage = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ForEach { operations, .. }
                if operations.iter().any(|operation| matches!(
                    operation,
                    Operation::If { then_operations, .. }
                        if then_operations.iter().any(|operation| matches!(
                            operation,
                            Operation::ProposeEvent {
                                kind: ProposalKind::Damage,
                                ..
                            }
                        ))
                ))
        )
    });
    if !(has_tap && has_flying_query && has_damage) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-set tap and flying damage resolution",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Tap ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Variable(NumberVariable::ChosenX),
        style: NumberStyle::Digits,
    }));
    output.text(" target creatures. ");
    output.token(RulesTextToken::CardName(face.card_name));
    output.text(" deals 2 damage to each of those creatures with flying.");
    Ok(output.finish())
}
