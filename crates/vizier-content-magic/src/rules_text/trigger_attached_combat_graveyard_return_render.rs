use super::super::fragments::{TokenBuilder, target_zone_card_phrase};
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityZone, DefinitionCatalog, TargetPredicate, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::ProgramKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached combat optional graveyard return");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    if ability.kind != crate::AbilityKind::Triggered
        || trigger.event != TriggerEventKind::Damage
        || trigger.subject != TriggerSubject::AttachedCreatureCombatDamage
        || trigger.object_filter != Some(TargetPredicate::Player)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.exclude_source
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.captures.is_empty()
        || target.minimum != 1
        || target.maximum != 1
        || target.predicate
            != (TargetPredicate::SourceControllerZoneCards {
                zone: AbilityZone::Graveyard,
                card_types: vec![creature],
            })
        || program.kind != ProgramKind::TriggerResolution
    {
        return Err(invalid());
    }
    super::super::optional_target_move_decode::validate(catalog, ability)?;
    let mut output = TokenBuilder::default();
    output.text(
        "Whenever enchanted creature deals combat damage to a player, you may return target ",
    );
    output.extend(target_zone_card_phrase(catalog, target, "from")?);
    output.text(" to your hand.");
    Ok(output.finish())
}
