use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TokenDefinition,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::{Operation, ProposalKind, ValueType};

use super::decode::ProgramDecoder;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject,
};
use super::misc_render::resolution_program;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(program)?;
    let draw_before = match program.operations.as_slice() {
        [
            Operation::ConstInt { out: one, value: 1 },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: draw,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs: create,
            },
            Operation::Return,
        ] if program.parameters.len() == 2
            && program.parameters[0].value_type == ValueType::Definition
            && program.parameters[1].value_type == ValueType::Player
            && draw.as_slice() == [program.parameters[1], *one]
            && create.as_slice() == [program.parameters[0], program.parameters[1], *one] =>
        {
            true
        }
        _ => {
            if decoder.create_token_count()? != crate::ResolutionNumberExpression::Constant(1) {
                return Err(RulesTextErrorKind::InvalidProgramShape("one Clue creation"));
            }
            false
        }
    };
    let mut output = TokenBuilder::default();
    let death_group = super::death_group_render::append_prefix(&mut output, catalog, ability)?;
    if death_group
        || super::nontoken_death_token_render::append_prefix(&mut output, catalog, face, ability)?
    {
        output.text(", investigate.");
    } else if let Some(trigger) = &ability.trigger {
        if trigger.event == TriggerEventKind::EvidenceCollected
            && trigger.subject == TriggerSubject::Any
            && trigger.controller_scope == crate::TriggerControllerScope::SourceController
            && trigger.from_zone.is_none()
            && trigger.to_zone.is_none()
            && trigger.object_filter.is_none()
            && trigger.step.is_none()
        {
            output.text("Whenever you collect evidence, investigate.");
        } else if trigger.event == TriggerEventKind::Damage
            && trigger.subject == TriggerSubject::SourceCombatDamage
            && trigger.object_filter == Some(crate::TargetPredicate::Player)
            && trigger.from_zone.is_none()
            && trigger.to_zone.is_none()
            && trigger.step.is_none()
        {
            output.text("Whenever ");
            output.extend(object_subject(catalog, face, false));
            output.text(" deals combat damage to a player, investigate.");
        } else {
            let event = match (trigger.from_zone, trigger.to_zone) {
                (Some(AbilityZone::Battlefield), Some(AbilityZone::Graveyard)) => " dies",
                (None, Some(AbilityZone::Battlefield)) => " enters",
                _ => {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "source entry or death investigate trigger",
                    ));
                }
            };
            if trigger.event != TriggerEventKind::ZoneChange
                || trigger.subject != TriggerSubject::Source
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "source entry or death investigate trigger",
                ));
            }
            output.text("When ");
            output.extend(object_subject(catalog, face, false));
            output.text(event);
            output.text(", investigate.");
        }
    } else if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
        output.text("Investigate.");
    } else {
        if draw_before {
            output.text("Draw a card. ");
        }
        output.text("Investigate.");
    }
    if death_group {
        if ability.token_definitions.len() != 1 {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "investigate creates one defined Clue",
            ));
        }
    } else {
        append_clue_reminder(&mut output, ability)?;
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn append_clue_reminder(
    output: &mut TokenBuilder,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    if ability.token_definitions.len() != 1 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "investigate creates one defined Clue",
        ));
    }
    append_reminder(output);
    Ok(())
}

pub(super) fn append_reminder(output: &mut TokenBuilder) {
    output.text(
        " (Create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")",
    );
}

pub(super) fn is_clue(catalog: &DefinitionCatalog, token: &TokenDefinition) -> bool {
    let Some(artifact) = catalog.registries.card_types.id_for("Artifact") else {
        return false;
    };
    let Some(clue) = catalog.registries.subtypes.id_for("Clue") else {
        return false;
    };
    token.type_line.card_types == [artifact] && token.type_line.subtypes == [clue]
}
