use vizier_rules::{ActionKind, Operation, ProposalKind, RegionKind};

use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, TargetPredicate};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, append_spell_additional_costs, target_phrase};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "damage then scry resolution program",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let [target_parameter, .., controller] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damage then scry parameters",
        ));
    };
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one damage then scry target",
        ));
    };
    let counted = super::object_count_render::decode_target_damage(catalog, program);
    if ability.kind != AbilityKind::Spell
        || (counted.is_none()
            && !matches!(
                target.predicate,
                TargetPredicate::Any | TargetPredicate::CreatureOrPlaneswalker
            ))
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "targeted damage then scry spell",
        ));
    }
    decoder.require_player_parameter(*controller)?;
    let [recipient, amount] = decoder.unique_proposal(ProposalKind::Damage)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damage then scry proposal operands",
        ));
    };
    if recipient != target_parameter {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damage then scry validated target",
        ));
    }
    decoder.require_validated_target(*recipient)?;

    let [chooser, library, count, destination] =
        decoder.unique_action(ActionKind::ReorderRegionTop)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damage then scry action operands",
        ));
    };
    if chooser != controller
        || library != destination
        || !decoder.resolves_region(*library, RegionKind::Library, Some(*controller))
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damage then scry controller library",
        ));
    }
    let count = decoder.integer(*count)?;
    if count <= 0 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "positive scry count",
        ));
    }
    let mut output = TokenBuilder::default();
    append_spell_additional_costs(catalog, &mut output, ability)?;
    super::numeric_render::append_damage_source(&mut output, catalog, face, ability);
    if let Some((selection, operations)) = counted {
        if !matches!(
            operations,
            [
                Operation::ResolveRegion { .. },
                Operation::ConstInt { .. },
                Operation::ApplyAction {
                    kind: ActionKind::ReorderRegionTop,
                    ..
                },
                Operation::Return
            ]
        ) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "ordered counted damage then scry",
            ));
        }
        selection.append_damage(&mut output, catalog, target)?;
    } else {
        output.text(" deals ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: decoder.number(*amount)?,
            style: NumberStyle::Digits,
        }));
        output.text(" damage to ");
        if target.predicate != TargetPredicate::Any {
            output.text("target ");
        }
        output.extend(target_phrase(catalog, target)?);
        output.text(".");
    }
    output.text(format!(" Scry {count}."));
    Ok(output.finish())
}
