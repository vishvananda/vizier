//! Render the typed cloak pile and face-up actions, including their target predicates.
use super::fragments::{TokenBuilder, target_phrase};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{ActionKind, Operation};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("cloak pile action");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let mut output = TokenBuilder::default();
    if let Some(instruction) = crate::cloak_program::decode(program) {
        match instruction.procedure {
            vizier_rules::CloakProcedure::TargetAndLibrary if ability.targets.len()==1 => {
                output.text("Exile target ");output.extend(target_phrase(catalog,&ability.targets[0])?);
                output.text(" and the top ");output.token(RulesTextToken::Number(NumberToken { expression:crate::NumberExpr::Constant(i64::from(instruction.amount)),style:NumberStyle::Word }));
                output.text(" cards of your library in a face-down pile, shuffle that pile, then cloak those cards.");
                if instruction.tapped { output.text(" They enter tapped."); }
            }
            vizier_rules::CloakProcedure::DisguiseSubset => output.text("Exile any number of face-up creatures you control with disguise in a face-down pile, shuffle that pile, then cloak them."),
            _ => return Err(invalid()),
        }
        return Ok(output.finish());
    }
    match program.operations.as_slice() {
        [
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::TurnSourceFaceUp,
                inputs,
                ..
            },
            Operation::Return,
        ] if inputs == &[*target]
            && ability.targets.len() == 1
            && ability.targets[0].predicate == crate::TargetPredicate::FaceDownCreature =>
        {
            output.text("Turn target face-down creature face up.");
        }
        _ => return Err(invalid()),
    }
    Ok(output.finish())
}
