//! Source-blind rendering of entry-triggered directed attack requirements.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TargetPredicate,
    TriggerEventKind, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("entry directed attack requirement");
    let Some(trigger) = &ability.trigger else {
        return Err(invalid());
    };
    let [creature, player] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let kind = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.from_zone.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
        || creature.minimum != 1
        || creature.maximum != 1
        || player.minimum != 1
        || player.maximum != 1
        || creature.predicate != TargetPredicate::PermanentTypes(vec![kind])
        || player.predicate != TargetPredicate::OpponentPlayer
        || super::misc_render::resolution_program(catalog, ability)?
            != &crate::attack_player::program()
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(
        "When this creature enters, target creature attacks target opponent this turn if able."
            .to_owned(),
    )])
}

pub(super) fn random_opponent(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("random directed attack requirement");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(crate::TriggerStep::BeginningOfCombat)
        || trigger.controller_scope != crate::TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
        || trigger.object_filter.is_some()
        || !trigger.captures.is_empty()
        || !ability.targets.is_empty()
        || super::misc_render::resolution_program(catalog, ability)?
            != &crate::attack_player::random_opponent_program()
    {
        return Err(invalid());
    }
    let mut output = vec![RulesTextToken::Text(
        "At the beginning of combat on your turn, choose an opponent at random. ".to_owned(),
    )];
    output.extend(super::fragments::source_subject(
        catalog, face, ability, true,
    ));
    output.push(RulesTextToken::Text(
        " attacks that player this combat if able.".to_owned(),
    ));
    Ok(output)
}
