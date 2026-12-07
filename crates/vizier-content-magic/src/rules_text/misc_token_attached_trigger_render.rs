//! Render token creation triggered by the enchanted creature changing zones.

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, AbilityZone, DefinitionCatalog,
    ResolutionNumberExpression, TargetPredicate, TriggerControllerScope, TriggerEventKind,
    TriggerSubject, ZoneChangeReasonFilter,
};

use super::{RulesTextErrorKind, RulesTextToken};

pub(super) fn supports(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.subject == TriggerSubject::AttachedObject
            && trigger.event == TriggerEventKind::ZoneChange
            && catalog
                .registries
                .card_types
                .id_for("Creature")
                .is_some_and(|creature| {
                    trigger.object_filter == Some(TargetPredicate::PermanentTypes(vec![creature]))
                })
    })
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached token trigger");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    let death = trigger.to_zone == Some(AbilityZone::Graveyard);
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || (!death && trigger.to_zone.is_some())
        || trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![creature]))
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || !trigger.additional_events.is_empty()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || trigger.exclude_source
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || !trigger.captures.is_empty()
        || trigger.condition_program.is_some()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
        || ability.resolution_sacrifice.is_some()
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let program = super::resolution_program(catalog, ability)?;
    let decoder = super::ProgramDecoder::new(program)?;
    let count = decoder.create_token_count()?;
    if !matches!(
        program.kind,
        vizier_rules::ProgramKind::Resolution | vizier_rules::ProgramKind::TriggerResolution
    ) || !program.captures.is_empty()
        || !matches!(
            program.operations.as_slice(),
            [
                vizier_rules::Operation::ConstInt { .. }
                    | vizier_rules::Operation::Query {
                        kind: vizier_rules::QueryKind::ObjectPower,
                        ..
                    },
                vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::CreateToken,
                    ..
                },
                vizier_rules::Operation::Return,
            ]
        )
        || decoder.creates_tapped_token()?
    {
        return Err(invalid());
    }
    let quantity = match count {
        ResolutionNumberExpression::Constant(amount)
            if amount >= 0 && program.parameters.len() == 2 =>
        {
            super::TokenQuantity::Fixed(amount)
        }
        ResolutionNumberExpression::SourcePower if program.parameters.len() == 3 => {
            super::TokenQuantity::SourcePower
        }
        _ => return Err(invalid()),
    };
    let [token_id] = ability.token_definitions.as_slice() else {
        return Err(invalid());
    };
    let token = catalog.token(*token_id).ok_or_else(invalid)?;
    let mut output = super::TokenBuilder::default();
    output.text("When ");
    output.extend(super::super::fragments::attached_subject(
        catalog, face, false,
    )?);
    output.text(if death {
        " dies, "
    } else {
        " leaves the battlefield, "
    });
    let appended =
        super::append_token_creation(&mut output, catalog, face, quantity, token, true, false)?;
    if appended {
        output.text(
            if matches!(count, ResolutionNumberExpression::SourcePower) {
                ", where X is its power."
            } else {
                "."
            },
        );
    }
    Ok(output.finish())
}
