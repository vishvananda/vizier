use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TriggerEventKind,
    TriggerSubject,
};
pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached departure controller source return");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone.is_some()
        || !ability.targets.is_empty()
        || *program != crate::attached_controller_return::program()
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text("When enchanted creature leaves the battlefield, that creature's controller returns this Aura from its owner's graveyard to the battlefield.".into())])
}
