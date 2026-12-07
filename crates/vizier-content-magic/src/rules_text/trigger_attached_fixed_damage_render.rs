use vizier_rules::{ProgramKind, ProposalKind, ValueType};

use super::super::decode::ProgramDecoder;
use super::super::fragments::{TokenBuilder, attached_target_card_type};
use super::super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use super::number;
use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog, TriggerControllerScope,
    TriggerEventKind, TriggerStep, TriggerSubject,
};

pub(crate) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or(invalid("attached damage mechanic"))?
        .external_id
        .as_str();
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(invalid("attached damage trigger"))?;
    if !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || trigger.from_zone.is_some()
        || trigger.to_zone
            != (if mechanic == "trigger.source_entry_attached_damage" {
                Some(crate::AbilityZone::Battlefield)
            } else {
                None
            })
    {
        return Err(invalid("attached damage trigger shape"));
    }
    match mechanic {
        "trigger.source_entry_attached_damage"
            if trigger.event == TriggerEventKind::ZoneChange
                && trigger.step.is_none()
                && trigger.subject == TriggerSubject::Source
                && trigger.controller_scope == TriggerControllerScope::Any => {}
        "trigger.upkeep_attached_damage"
            if trigger.event == TriggerEventKind::StepOrPhase
                && trigger.step == Some(TriggerStep::Upkeep)
                && trigger.subject == TriggerSubject::AttachedObject
                && trigger.controller_scope == TriggerControllerScope::SourceController => {}
        _ => return Err(invalid("attached damage event")),
    }

    if !ability.targets.is_empty() {
        return Err(invalid("untargeted attached damage"));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(invalid("attached damage resolution"))?;
    if program.kind != ProgramKind::TriggerResolution
        || program.parameters.len() != 2
        || program.parameters[0].value_type != ValueType::Target
        || program.parameters[1].value_type != ValueType::Ability
    {
        return Err(invalid("attached damage parameters"));
    }
    let decoder = ProgramDecoder::new(program)?;
    let [recipient, amount] = decoder.proposal(ProposalKind::Damage)? else {
        return Err(invalid("attached damage proposal"));
    };
    if recipient.value_type != ValueType::Target || recipient != &program.parameters[0] {
        return Err(invalid("attached damage subject"));
    }
    let crate::NumberExpr::Constant(amount) = decoder.number(*amount)? else {
        return Err(invalid("fixed attached damage amount"));
    };
    if amount <= 0 {
        return Err(invalid("positive attached damage amount"));
    }

    let mut output = TokenBuilder::default();
    if mechanic == "trigger.source_entry_attached_damage" {
        output.text("When ");
        output.extend(super::super::fragments::source_subject(
            catalog, face, ability, false,
        ));
        output.text(
            if ability
                .traits
                .contains(&AbilityTrait::CardNameSelfReference)
            {
                " enters the battlefield, it deals "
            } else {
                " enters, it deals "
            },
        );
    } else {
        output.text("At the beginning of your upkeep, this Aura deals ");
    }
    output.token(number(crate::NumberExpr::Constant(amount)));
    output.text(" damage to enchanted ");
    output.token(RulesTextToken::CardType(
        attached_target_card_type(catalog, face)?,
        TermCase::Lowercase,
    ));
    output.text(".");
    Ok(output.finish())
}

fn invalid(shape: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(shape)
}
