//! Render the controller draw from its typed damage trigger and program.
use super::super::fragments::{TokenBuilder, indefinite_article_for_text};
use super::super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use crate::{
    AbilityDefinition, DefinitionCatalog, TargetPredicate, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, Register, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("combat damage controller draw");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let damaged_player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    let controller = Register::new(2, ValueType::Player);
    if trigger.event != TriggerEventKind::Damage
        || !matches!(
            trigger.subject,
            TriggerSubject::SourceCombatDamage
                | TriggerSubject::ControlledEnchantedCreatureCombatDamage
                | TriggerSubject::ControlledCreatureSubtypeCombatDamage(_)
                | TriggerSubject::ControlledCreatureCombatDamage
        )
        || trigger.object_filter != Some(TargetPredicate::Player)
        || trigger.controller_scope
            != if matches!(
                trigger.subject,
                TriggerSubject::ControlledEnchantedCreatureCombatDamage
                    | TriggerSubject::ControlledCreatureSubtypeCombatDamage(_)
                    | TriggerSubject::ControlledCreatureCombatDamage
            ) {
                TriggerControllerScope::SourceController
            } else {
                TriggerControllerScope::Any
            }
        || trigger.exclude_source
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.captures.is_empty()
        || !ability.targets.is_empty()
        || program.kind != ProgramKind::TriggerResolution
        || program.parameters != [damaged_player, controller]
        || program.operations
            != [
                Operation::ConstInt {
                    out: count,
                    value: 1,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs: vec![controller, count],
                },
                Operation::Return,
            ]
    {
        return Err(invalid());
    }
    if let TriggerSubject::ControlledCreatureSubtypeCombatDamage(subtype) = trigger.subject {
        let subtype_name = catalog
            .registries
            .subtypes
            .get(subtype)
            .ok_or_else(invalid)?;
        let mut output = TokenBuilder::default();
        output.text("Whenever ");
        output.text(indefinite_article_for_text(&subtype_name.external_id));
        output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
        output.text(" you control deals combat damage to a player, draw a card.");
        return Ok(output.finish());
    }
    Ok(vec![RulesTextToken::Text(
        if trigger.subject == TriggerSubject::ControlledCreatureCombatDamage {
            "Whenever a creature you control deals combat damage to a player, draw a card."
        } else if trigger.subject == TriggerSubject::ControlledEnchantedCreatureCombatDamage {
            "Whenever an enchanted creature you control deals combat damage to a player, draw a card."
        } else {
            "Whenever this creature deals combat damage to a player, draw a card."
        }.to_owned(),
    )])
}
