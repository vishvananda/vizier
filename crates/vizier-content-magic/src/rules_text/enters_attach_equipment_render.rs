use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    TargetControllerRelation, TargetPredicate, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ActionKind, Operation};

use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("equipment entry attachment");
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let Some(trigger) = ability.trigger.as_ref() else {
        return Err(invalid());
    };
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || !matches!(
            trigger.intervening_condition,
            None | Some(crate::TriggerConditionDefinition::SourceGiftPromised)
        )
        || trigger.observation_condition.is_some()
        || target.minimum != 1
        || target.maximum != 1
        || !matches!(
            &target.predicate,
            TargetPredicate::PermanentCharacteristics {
                required_types,
                controller: TargetControllerRelation::SourceController,
                ..
            } if required_types.as_slice() == [creature]
        )
    {
        return Err(invalid());
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [parameter] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::AttachSourceToTarget,
            inputs,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if validated != parameter || inputs.as_slice() != [*parameter] {
        return Err(invalid());
    }
    let sentence = if trigger.intervening_condition
        == Some(crate::TriggerConditionDefinition::SourceGiftPromised)
    {
        "When this Equipment enters, if the gift was promised, attach it to target creature you control."
    } else {
        "When this Equipment enters, attach it to target creature you control."
    };
    Ok(vec![RulesTextToken::Text(sentence.into())])
}
