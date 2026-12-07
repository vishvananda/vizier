use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, DefinitionCatalog, PermanentType, ResolutionSacrificeChooser,
    ResolutionSacrificeOutcome, TargetPredicate, TriggerControllerScope, TriggerEventKind,
    TriggerPlayer, TriggerStep,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("upkeep creature sacrifice");
    let trigger = ability.trigger.as_deref().ok_or_else(invalid)?;
    let Some(sacrifice) = ability.resolution_sacrifice.as_ref() else {
        return Err(invalid());
    };
    let creature = catalog
        .registries
        .card_types
        .id_for(PermanentType::Creature.oracle_name())
        .ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || ability.resolution_payment.is_some()
        || trigger.object_filter.is_some()
        || trigger.intervening_condition.is_some()
        || sacrifice.predicate != TargetPredicate::PermanentTypes(vec![creature])
        || sacrifice.controller != TriggerPlayer::AbilityController
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.exclude_source
        || sacrifice.source_only
        || sacrifice.minimum != 1
        || sacrifice.effect_on != ResolutionSacrificeOutcome::Unavailable
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(
        "At the beginning of your upkeep, sacrifice a creature.".to_owned(),
    )])
}
