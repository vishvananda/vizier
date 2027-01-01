//! A block observer that names the attacker or the blocker keeps the other
//! creature, the attacker and the blocker, one object parameter each.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{
    AbilityDefinition, AbilityTrait, DefinitionCatalog, TriggerCapture, TriggerDefinition,
    TriggerEventKind, TriggerSubject,
};

pub(super) fn valid(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    trigger: &TriggerDefinition,
) -> bool {
    let observer = trigger.subject == TriggerSubject::CombatAttacker
        || trigger.subject == TriggerSubject::CombatBlocker
        || trigger.subject.observes_block_pairs()
        || (trigger.subject == TriggerSubject::AttachedObject
            && ability.traits.contains(&AbilityTrait::UsesAttachedObject));
    trigger.captures == [TriggerCapture::BlockPairMembers]
        && (trigger.observes(TriggerEventKind::CombatBlock)
            || trigger.observes(TriggerEventKind::CreatureBlocks))
        && observer
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                program
                    .parameters
                    .iter()
                    .filter(|parameter| parameter.value_type == vizier_rules::ValueType::Object)
                    .count()
                    >= 3
            })
}
