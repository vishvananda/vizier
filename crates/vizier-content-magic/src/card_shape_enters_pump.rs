//! Exact typed shape for a creature's enter trigger that pumps one target creature.

use crate::ability_contract::unstaged_metadata;
use crate::rules_text::{DecodedPump, decode_pump};
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityTrait, AbilityZone, DefinitionCatalog,
    NumberExpr, SourceTapCondition, TargetChooser, TargetGroupDefinition, TargetPredicate,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerControllerScope,
    TriggerDefinition, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};
use vizier_rules::DurationKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntersPumpTarget {
    pub power: i64,
    pub toughness: i64,
}

#[must_use]
pub fn decode_enters_pump_target(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<EntersPumpTarget> {
    let [
        TargetGroupDefinition {
            predicate: TargetPredicate::PermanentTypes(_),
            ..
        },
    ] = ability.targets.as_slice()
    else {
        return None;
    };
    decode_entry_pump_target(catalog, ability)
}

pub(crate) fn decode_entry_pump_target(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<EntersPumpTarget> {
    let creature = catalog.registries.card_types.id_for("Creature")?;
    let [
        TargetGroupDefinition {
            maximum_source_counter: None,
            minimum: 1,
            maximum: 1,
            predicate,
            distinct: true,
            chooser: TargetChooser::AbilityController,
        },
    ] = ability.targets.as_slice()
    else {
        return None;
    };
    if !matches!(
        predicate,
        TargetPredicate::PermanentTypes(types)
            | TargetPredicate::PermanentCharacteristics { required_types: types, .. }
            if types.as_slice() == [creature]
    ) {
        return None;
    }
    let expected_trigger = TriggerDefinition {
        event: TriggerEventKind::ZoneChange,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        condition_program: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: Some(AbilityZone::Battlefield),
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Source,
        captures: Vec::new(),
        observation_condition: None,
    };
    if ability.kind != AbilityKind::Triggered
        || !unstaged_metadata(ability)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || ability.trigger.as_deref() != Some(&expected_trigger)
        || ability.traits != std::collections::BTreeSet::from([AbilityTrait::TriggeredAbility])
        || ability.captures.len() != 3
        || !ability.static_contributions.is_empty()
        || ability.programs
            != (AbilityPrograms {
                resolution: ability.programs.resolution,
                continuous: ability.programs.continuous.clone(),
                ..AbilityPrograms::default()
            })
    {
        return None;
    }
    let DecodedPump {
        power: NumberExpr::Constant(power),
        toughness: NumberExpr::Constant(toughness),
        duration: DurationKind::UntilEndOfTurn,
    } = decode_pump(catalog, ability).ok()?
    else {
        return None;
    };
    Some(EntersPumpTarget { power, toughness })
}
