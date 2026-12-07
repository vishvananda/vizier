use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TargetPredicate};
use vizier_rules::{Operation, Program, ProposalKind};

use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix, target_phrase};
use super::numeric_render::append_damage_source;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one combat-creature damage target",
        ));
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.predicate != TargetPredicate::AttackingOrBlockingCreature
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one distinct attacking or blocking creature target",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source-power damage resolution program",
        ))?;
    if !is_source_power_damage_program(program) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damage proposal using the validated target and source power",
        ));
    }
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "activated source-power damage ability",
        ))?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    append_damage_source(&mut output, catalog, face, ability);
    output.text(" deals damage equal to its power to target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(".");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn is_source_power_damage_program(program: &Program) -> bool {
    let Some(Operation::ProposeEvent {
        kind: ProposalKind::Damage,
        inputs,
    }) = program
        .operations
        .iter()
        .find(|operation| matches!(operation, Operation::ProposeEvent { .. }))
    else {
        return false;
    };
    let [_, amount] = inputs.as_slice() else {
        return false;
    };
    super::decode::ProgramDecoder::new(program).and_then(|decoder| decoder.number(*amount))
        == Ok(crate::NumberExpr::Variable(crate::NumberVariable::Star))
}
