use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, DefinitionCatalog, PermanentType,
    SourceTapCondition, TargetPredicate, TriggerCapture, TriggerControllerScope, TriggerEventKind,
    TriggerSubject, ZoneChangeReasonFilter,
};

use super::super::token::{RulesTextErrorKind, RulesTextToken};

#[derive(Clone, Copy)]
enum ReturnDestination {
    OwnerHand,
    SourceControllerBattlefield,
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    mechanic: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached-object return trigger");
    let (permanent_type, destination, text) = contract(mechanic).ok_or_else(invalid)?;
    let card_type = catalog
        .registries
        .card_types
        .id_for(permanent_type.oracle_name())
        .ok_or_else(invalid)?;
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-object return ability axes",
        ));
    }
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-object return zone event",
        ));
    }
    if trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![card_type]))
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.exclude_source
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-object return event object",
        ));
    }
    let captures_match = trigger.captures == [TriggerCapture::ZoneChangeSuccessor];
    if !captures_match
        || trigger.condition_program.is_some()
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-object return trigger conditions",
        ));
    }
    if ability.programs.condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-object return resolution options",
        ));
    }
    match destination {
        ReturnDestination::OwnerHand => {
            super::super::trigger_owner_hand_render::validate_program(catalog, ability)?;
        }
        ReturnDestination::SourceControllerBattlefield => {
            validate_source_controller_battlefield_program(catalog, ability)?;
        }
    }
    Ok(vec![RulesTextToken::Text(text.to_owned())])
}

fn contract(mechanic: &str) -> Option<(PermanentType, ReturnDestination, &'static str)> {
    match mechanic {
        "trigger.attached_artifact_put_into_graveyard_returned_to_owner_hand" => Some((
            PermanentType::Artifact,
            ReturnDestination::OwnerHand,
            "When enchanted artifact is put into a graveyard, return that card to its owner's hand.",
        )),
        "trigger.attached_creature_dies_returned_under_source_control" => Some((
            PermanentType::Creature,
            ReturnDestination::SourceControllerBattlefield,
            "When enchanted creature dies, return that card to the battlefield under your control.",
        )),
        "trigger.attached_land_dies_returned_to_owner_hand" => Some((
            PermanentType::Land,
            ReturnDestination::OwnerHand,
            "When enchanted land dies, return that card to its owner's hand.",
        )),
        _ => None,
    }
}

fn validate_source_controller_battlefield_program(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached creature return program");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if *program
        != crate::zone_change_return::program(
            crate::zone_change_return::Destination::ControllerBattlefield,
        )
    {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use super::{ReturnDestination, contract};
    use crate::PermanentType;

    pub(in crate::rules_text) fn assert_attached_object_return_contracts_match_their_subject_and_destination()
     {
        assert!(matches!(
            contract("trigger.attached_artifact_put_into_graveyard_returned_to_owner_hand"),
            Some((PermanentType::Artifact, ReturnDestination::OwnerHand, _))
        ));
        assert!(matches!(
            contract("trigger.attached_creature_dies_returned_under_source_control"),
            Some((
                PermanentType::Creature,
                ReturnDestination::SourceControllerBattlefield,
                _
            ))
        ));
        assert!(matches!(
            contract("trigger.attached_land_dies_returned_to_owner_hand"),
            Some((PermanentType::Land, ReturnDestination::OwnerHand, _))
        ));
    }
}
