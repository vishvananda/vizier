//! Crew and Saddle use the same tap payment. Identify its purpose from
//! the linked resolution and continuous programs, including the source
//! capture. Neither the permanent's subtypes nor the threshold identify it.
use crate::{
    AbilityDefinition, AbilityKind, ActivationSourceDisposition, ActivationTiming,
    AdditionalCostDefinition, CardTypeChangeMode, DefinitionCatalog, PermanentType,
    StaticOperation, decode_static_operation,
};
use vizier_rules::{ActionKind, DurationKind, Operation, ProgramKind, ValueType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TotalPowerCost {
    Crew(u16),
    Saddle(u16),
}

impl DefinitionCatalog {
    /// Classify the two keyword activations that permit as-though power.
    #[must_use]
    pub fn total_power_cost(&self, ability: &AbilityDefinition) -> Option<TotalPowerCost> {
        let [
            AdditionalCostDefinition::TapCreaturesTotalPower {
                minimum_power,
                exclude_source: true,
            },
        ] = ability.additional_costs.as_slice()
        else {
            return None;
        };
        let activation = ability.activation.as_ref()?;
        let cost = self.cost(activation.mana_cost?)?;
        if ability.kind != AbilityKind::Activated
            || !cost.symbols.is_empty()
            || activation.taps_source
            || activation.untaps_source
            || activation.source_disposition != ActivationSourceDisposition::None
            || !ability.targets.is_empty()
        {
            return None;
        }
        let program = self.program(ability.programs.resolution?)?;
        if program.kind != ProgramKind::Resolution {
            return None;
        }
        match (
            program.parameters.as_slice(),
            program.operations.as_slice(),
            ability.programs.continuous.as_slice(),
        ) {
            (
                [source],
                [
                    Operation::ApplyAction {
                        kind: ActionKind::BecomeSaddled,
                        inputs,
                        continuation_slot: None,
                        item_bound: 1,
                    },
                    Operation::Return,
                ],
                [],
            ) if source.value_type == ValueType::Target
                && inputs.as_slice() == [*source]
                && program.captures.is_empty()
                && activation.timing == ActivationTiming::Sorcery =>
            {
                Some(TotalPowerCost::Saddle(*minimum_power))
            }
            (
                [source, origin],
                [
                    Operation::ValidateTarget {
                        target,
                        target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
                    },
                    Operation::Capture { capture_tag, value },
                    Operation::ConstDuration {
                        out: duration,
                        value: DurationKind::UntilEndOfTurn,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CreateContinuousEffect,
                        inputs,
                        continuation_slot: None,
                        item_bound: 1,
                    },
                    Operation::Return,
                ],
                [axis],
            ) if source == target
                && source == value
                && source.value_type == ValueType::Target
                && origin.value_type == ValueType::Ability
                && inputs.as_slice() == [*origin, *duration] =>
            {
                let StaticOperation::ChangeCapturedCardTypes {
                    target_capture,
                    card_types,
                    subtype: None,
                    type_change: CardTypeChangeMode::RetainExisting,
                } = decode_static_operation(self.program(*axis)?).ok()?
                else {
                    return None;
                };
                (target_capture == *capture_tag
                    && card_types
                        .into_iter()
                        .flatten()
                        .eq([PermanentType::Artifact, PermanentType::Creature]))
                .then_some(TotalPowerCost::Crew(*minimum_power))
            }
            _ => None,
        }
    }
}
