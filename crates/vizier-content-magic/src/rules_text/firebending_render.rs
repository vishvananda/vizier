//! Decode firebending from its complete executable trigger and mana action.
use super::super::token::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
};
use super::{CanonicalAbility, RulesTextRenderer};
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityZone, SourceTapCondition,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerControllerScope,
    TriggerDefinition, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};
use vizier_rules::{ActionKind, Operation, ProgramKind, QueryKind, Register, ValueType};

impl RulesTextRenderer<'_> {
    pub(super) fn render_firebending(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let invalid =
            || RulesTextErrorKind::InvalidProgramShape("firebending attack trigger and phase mana");
        let expected = TriggerDefinition {
            event: TriggerEventKind::AttackersDeclared,
            additional_events: Vec::new(),
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            activation_cost_filter: TriggerActivationCostFilter::Any,
            activation_kind_filter: TriggerActivationKindFilter::Any,
            condition_program: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: TriggerControllerScope::SourceController,
            exclude_source: false,
            subject: TriggerSubject::Source,
            captures: Vec::new(),
            observation_condition: None,
        };
        if !crate::ability_contract::unstaged_metadata(ability)
            || ability.kind != AbilityKind::Triggered
            || ability.trigger.as_deref() != Some(&expected)
            || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
            || !ability.targets.is_empty()
            || !ability.static_contributions.is_empty()
            || ability.programs
                != (AbilityPrograms {
                    resolution: ability.programs.resolution,
                    ..AbilityPrograms::default()
                })
        {
            return Err(invalid());
        }
        let program = ability
            .programs
            .resolution
            .and_then(|id| self.catalog.program(id))
            .ok_or_else(invalid)?;
        let player = Register::new(0, ValueType::Player);
        let source = Register::new(1, ValueType::Object);
        let resource = Register::new(2, ValueType::Int);
        let amount = Register::new(3, ValueType::Int);
        let [
            Operation::ConstInt { out: r, value: 3 },
            quantity,
            Operation::ApplyAction {
                kind: ActionKind::ProducePhaseMana,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            return Err(invalid());
        };
        if program.kind != ProgramKind::TriggerResolution
            || !program.captures.is_empty()
            || *r != resource
            || inputs.as_slice() != [player, resource, amount]
        {
            return Err(invalid());
        }
        let suffix = match quantity {
            Operation::ConstInt { out, value }
                if *out == amount
                    && *value >= 0
                    && u32::try_from(*value).is_ok()
                    && program.parameters == [player] =>
            {
                value.to_string()
            }
            Operation::Query {
                out,
                kind: QueryKind::ObjectPower,
                inputs,
            } if *out == amount
                && inputs.as_slice() == [source]
                && program.parameters == [player, source] =>
            {
                "X, where X is this creature's power.".to_owned()
            }
            _ => return Err(invalid()),
        };
        let mut text = format!("Firebending {suffix}");
        if self.reminder_policy == ReminderPolicy::Standard {
            text.push_str(" (Whenever this creature attacks, add that much {R}. This mana lasts until end of combat.)");
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: vec![RulesTextToken::Text(text)],
        })
    }
}
