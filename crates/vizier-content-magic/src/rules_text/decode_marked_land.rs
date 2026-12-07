//! Exact counter-marked land operands, target restrictions and cleanup trigger.

use super::{decode::ProgramDecoder, token::RulesTextErrorKind};
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityTrait, AbilityZone,
    ActivationAuthority, ActivationDefinition, ActivationSourceDisposition, ActivationTiming,
    ActivationTracking, BasicLandType, CounterKind, DefinitionCatalog, SourceTapCondition,
    TargetChooser, TargetControllerRelation, TargetGroupDefinition, TargetOwnerRelation,
    TargetPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerStep, TriggerSubject,
    ZoneChangeReasonFilter,
};
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("counter-marked land contract")
}

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn marked_land(
        &self,
        catalog: &DefinitionCatalog,
        ability: &AbilityDefinition,
    ) -> Result<(CounterKind, BasicLandType), RulesTextErrorKind> {
        self.marked_land_metadata(ability, AbilityKind::Activated, ProgramKind::Resolution)?;
        let [target] = self.program.parameters.as_slice() else {
            return Err(invalid());
        };
        let [
            Operation::ValidateTarget {
                target: validated,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: counter,
                value: counter_tag,
            },
            Operation::ConstInt {
                out: land,
                value: land_tag,
            },
            Operation::ApplyAction {
                kind: ActionKind::MarkLandWithCounteredBasicLandType,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(invalid());
        };
        if target.value_type != ValueType::Target
            || counter.value_type != ValueType::Int
            || land.value_type != ValueType::Int
            || counter == land
            || target != validated
            || inputs.as_slice() != [*target, *counter, *land]
            || ability.trigger.is_some()
            || !ordinary_mark_activation(ability.activation.as_ref().ok_or_else(invalid)?)
        {
            return Err(invalid());
        }
        let counter = CounterKind::from_runtime_tag(*counter_tag).ok_or_else(invalid)?;
        let land = BasicLandType::ALL
            .into_iter()
            .find(|land| i64::from(land.runtime_bit()) == *land_tag)
            .ok_or_else(invalid)?;
        let expected = TargetGroupDefinition {
            maximum_source_counter: None,
            minimum: 1,
            maximum: 1,
            distinct: true,
            chooser: TargetChooser::AbilityController,
            predicate: TargetPredicate::PermanentCharacteristics {
                required_types: vec![
                    catalog
                        .registries
                        .card_types
                        .id_for("Land")
                        .ok_or_else(invalid)?,
                ],
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
                required_keywords: Vec::new(),
                required_colors: Vec::new(),
                excluded_types: Vec::new(),
                excluded_colors: Vec::new(),
                excluded_supertypes: Vec::new(),
                excluded_subtypes: vec![
                    catalog
                        .registries
                        .subtypes
                        .id_for(land.oracle_name())
                        .ok_or_else(invalid)?,
                ],
                excluded_keywords: Vec::new(),
                controller: TargetControllerRelation::Any,
                owner: TargetOwnerRelation::Any,
                nontoken: false,
                attacking: None,
                exclude_source: false,
                comparisons: Vec::new(),
            },
        };
        if ability.targets.as_slice() != [expected] {
            return Err(invalid());
        }
        Ok((counter, land))
    }

    pub(in crate::rules_text) fn marked_land_cleanup(
        &self,
        ability: &AbilityDefinition,
    ) -> Result<CounterKind, RulesTextErrorKind> {
        self.marked_land_metadata(
            ability,
            AbilityKind::Triggered,
            ProgramKind::TriggerResolution,
        )?;
        let [
            Operation::ConstInt {
                out: counter,
                value,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateMarkedLandCounterCleanup,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(invalid());
        };
        if !self.program.parameters.is_empty()
            || counter.value_type != ValueType::Int
            || inputs.as_slice() != [*counter]
            || ability.activation.is_some()
            || !ability.targets.is_empty()
            || ability.trigger.as_deref() != Some(&cleanup_trigger())
        {
            return Err(invalid());
        }
        CounterKind::from_runtime_tag(*value).ok_or_else(invalid)
    }

    fn marked_land_metadata(
        &self,
        ability: &AbilityDefinition,
        kind: AbilityKind,
        program_kind: ProgramKind,
    ) -> Result<(), RulesTextErrorKind> {
        let resolution = ability.programs.resolution.ok_or_else(invalid)?;
        let traits = match kind {
            AbilityKind::Activated => BTreeSet::new(),
            AbilityKind::Triggered => BTreeSet::from([AbilityTrait::TriggeredAbility]),
            _ => return Err(invalid()),
        };
        if !crate::ability_contract::unstaged_metadata_except_activation(ability)
            || ability.kind != kind
            || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
            || ability.traits != traits
            || !ability.captures.is_empty()
            || !ability.static_contributions.is_empty()
            || ability.programs
                != (AbilityPrograms {
                    resolution: Some(resolution),
                    ..AbilityPrograms::default()
                })
            || self.program.kind != program_kind
            || self.program.version != vizier_rules::IR_VERSION
            || self.program.continuation_version != vizier_rules::CONTINUATION_VERSION
            || !self.program.captures.is_empty()
        {
            return Err(invalid());
        }
        Ok(())
    }
}

fn ordinary_mark_activation(activation: &ActivationDefinition) -> bool {
    matches!(activation, ActivationDefinition {
        loyalty_cost: None,
        mana_cost: _, dynamic_mana_cost: None, variable_mana_cost_counter: None,
        taps_source: _, untaps_source: false, source_disposition: ActivationSourceDisposition::None,
        source_counter_cost: None, is_mana_ability: false, notes_mana_kind_slot: None,
        mana_kind_choices, mana_spend_restrictions, timing, conditions,
        tracking: ActivationTracking::None, authority: ActivationAuthority::Controller,
    } if mana_kind_choices.is_empty() && mana_spend_restrictions.is_empty()
        && conditions.is_empty() && *timing == ActivationTiming::during_step(TriggerStep::Upkeep, true))
}

fn cleanup_trigger() -> TriggerDefinition {
    TriggerDefinition {
        event: TriggerEventKind::ZoneChange,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        condition_program: None,
        intervening_condition: None,
        from_zone: Some(AbilityZone::Battlefield),
        to_zone: Some(AbilityZone::Graveyard),
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Source,
        captures: Vec::new(),
        observation_condition: None,
    }
}
