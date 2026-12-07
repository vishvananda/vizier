use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, DefinitionCatalog, PermanentType,
    SourceTapCondition, TargetPredicate, TriggerCapture, TriggerControllerScope, TriggerEventKind,
    TriggerSubject, ZoneChangeReasonFilter,
};

#[derive(Clone, Copy)]
enum ReturnCase {
    OwnerHand,
    DelayedAura,
    OwnerBattlefield,
    SourceControllerBattlefieldWithCounter,
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    mechanic: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached creature return trigger");
    let (case, text) = contract(mechanic).ok_or_else(invalid)?;
    let card_type = catalog
        .registries
        .card_types
        .id_for(PermanentType::Creature.oracle_name())
        .ok_or_else(invalid)?;
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.mode_choice.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_number_choice.is_some()
        || ability.resolution_subgame.is_some()
        || ability.activation.is_some()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || ability.programs.condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached creature return axes",
        ));
    }
    if trigger.event != TriggerEventKind::ZoneChange {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached creature return event kind",
        ));
    }
    if trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached creature return zones",
        ));
    }
    if trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![card_type]))
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.exclude_source
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached creature return subject",
        ));
    }
    if trigger.captures != [TriggerCapture::ZoneChangeSuccessor]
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
            "attached creature return trigger conditions",
        ));
    }
    let (destination, plus_one_counter) = match case {
        ReturnCase::DelayedAura => (vizier_content_return::Destination::OwnerBattlefield, false),
        ReturnCase::OwnerHand => (vizier_content_return::Destination::OwnerHand, false),
        ReturnCase::OwnerBattlefield => {
            (vizier_content_return::Destination::OwnerBattlefield, false)
        }
        ReturnCase::SourceControllerBattlefieldWithCounter => (
            vizier_content_return::Destination::SourceControllerBattlefield,
            true,
        ),
    };
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let expected = if matches!(case, ReturnCase::DelayedAura) {
        if !crate::delayed_aura_return::valid_pair(catalog, ability) {
            return Err(invalid());
        }
        let payload = catalog
            .linked_ability_pair(ability.id)
            .and_then(|id| catalog.ability(id))
            .and_then(|ability| ability.programs.resolution)
            .and_then(|id| catalog.program(id))
            .ok_or_else(invalid)?;
        if *payload != crate::delayed_aura_return::delayed_return_program() {
            return Err(invalid());
        }
        crate::delayed_aura_return::primary_program()
    } else {
        vizier_content_return::program(destination, plus_one_counter)
    };
    if *program != expected {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached creature return program",
        ));
    }
    Ok(vec![RulesTextToken::Text(text.to_owned())])
}

fn contract(mechanic: &str) -> Option<(ReturnCase, &'static str)> {
    match mechanic {
        "trigger.attached_creature_and_aura_return_next_end_step" => Some((
            ReturnCase::DelayedAura,
            "When enchanted creature dies, return that card to the battlefield under its owner's control. Return this card to the battlefield attached to that creature at the beginning of the next end step.",
        )),
        "trigger.attached_creature_returned_to_owner_hand" => Some((
            ReturnCase::OwnerHand,
            "When enchanted creature dies, return that card to its owner's hand.",
        )),
        "trigger.attached_creature_returned_to_owner_battlefield" => Some((
            ReturnCase::OwnerBattlefield,
            "When enchanted creature dies, return that card to the battlefield under its owner's control.",
        )),
        "trigger.attached_creature_returned_with_counter_under_source_control" => Some((
            ReturnCase::SourceControllerBattlefieldWithCounter,
            "When enchanted creature dies, return that card to the battlefield under your control with a +1/+1 counter on it.",
        )),
        _ => None,
    }
}

mod vizier_content_return {
    pub(super) use crate::attached_creature_return::{Destination, program};
}
