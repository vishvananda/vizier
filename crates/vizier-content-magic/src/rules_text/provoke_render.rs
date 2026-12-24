use super::super::token::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
};
use super::{CanonicalAbility, RulesTextRenderer};
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityTrait, AbilityZone, SourceTapCondition,
    TargetChooser, TargetGroupDefinition, TargetPredicate, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerControllerScope, TriggerDefinition, TriggerEventKind,
    TriggerSubject, ZoneChangeReasonFilter,
};

impl RulesTextRenderer<'_> {
    pub(super) fn render_provoke(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let trigger = TriggerDefinition {
            event: TriggerEventKind::AttackersDeclared,
            additional_events: vec![],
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
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Source,
            captures: vec![crate::TriggerCapture::DefendingPlayer],
            observation_condition: None,
        };
        let target = TargetGroupDefinition {
            maximum_source_counter: None,
            minimum: 1,
            maximum: 1,
            predicate: TargetPredicate::DefendingPlayerCreature,
            distinct: true,
            chooser: TargetChooser::AbilityController,
        };
        if !crate::ability_contract::unstaged_metadata(ability)
            || ability.kind != AbilityKind::Triggered
            || ability.trigger.as_deref() != Some(&trigger)
            || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
            || ability.targets.as_slice() != [target]
            || ability.traits
                != [
                    AbilityTrait::TriggeredAbility,
                    AbilityTrait::OptionalResolution,
                ]
                .into()
            || ability.captures != crate::provoke::resolution_program().captures
            || !ability.static_contributions.is_empty()
            || !matches!(ability.programs.continuous.as_slice(), [contribution]
                if self.catalog.program(*contribution)
                    == Some(&crate::provoke::contribution_program()))
            || ability.programs
                != (AbilityPrograms {
                    resolution: ability.programs.resolution,
                    continuous: ability.programs.continuous.clone(),
                    ..AbilityPrograms::default()
                })
            || ability
                .programs
                .resolution
                .and_then(|id| self.catalog.program(id))
                != Some(&crate::provoke::resolution_program())
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "provoke trigger, target and optional instruction",
            ));
        }
        let text = if self.reminder_policy == ReminderPolicy::Standard {
            format!("Provoke ({})", crate::provoke::REMINDER)
        } else {
            "Provoke".to_owned()
        };
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: vec![RulesTextToken::Text(text)],
        })
    }
}
