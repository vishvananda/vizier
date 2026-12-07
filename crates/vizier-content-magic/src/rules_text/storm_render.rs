use super::super::token::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
};
use super::{CanonicalAbility, RulesTextRenderer};
use crate::{
    AbilityDefinition, AbilityZone, TriggerCapture, TriggerControllerScope, TriggerEventKind,
    TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, ValueType};
impl RulesTextRenderer<'_> {
    pub(super) fn render_storm(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        self.validate_cast_copy(canonical, ability, TriggerCapture::PriorSpellsCastThisTurn)?;
        let mut text = "Storm".to_owned();
        if self.reminder_policy == ReminderPolicy::Standard {
            text.push_str(" (When you cast this spell, copy it for each spell cast before it this turn. You may choose new targets for the copies.)");
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: vec![RulesTextToken::Text(text)],
        })
    }
}

impl RulesTextRenderer<'_> {
    pub(super) fn validate_cast_copy(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        capture: TriggerCapture,
    ) -> Result<(), RulesTextErrorKind> {
        let invalid = || RulesTextErrorKind::InvalidProgramShape("cast trigger and spell copies");
        let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
        let program = ability
            .programs
            .resolution
            .and_then(|id| self.catalog.program(id))
            .ok_or_else(invalid)?;
        if canonical.kind != crate::AbilityKind::Triggered
            || trigger.controller_scope != TriggerControllerScope::SourceController
            || trigger.subject != TriggerSubject::Any
            || trigger.exclude_source
            || trigger.object_filter.is_some()
            || trigger.step.is_some()
            || trigger.from_zone.is_some()
            || trigger.to_zone.is_some()
            || !trigger.additional_events.is_empty()
            || trigger.observation_condition.is_some()
            || trigger.intervening_condition.is_some()
            || trigger.condition_program.is_some()
            || !ability.targets.is_empty()
            || trigger.event != TriggerEventKind::SpellCast
            || trigger.captures != [capture]
            || ability.active_zones.zones != [AbilityZone::Stack]
            || program
                .parameters
                .iter()
                .map(|p| p.value_type)
                .ne([ValueType::Object, ValueType::Int])
            || !matches!(program.operations.as_slice(), [Operation::ApplyAction { kind: ActionKind::CopyStackObject, inputs, .. }, Operation::Return] if inputs == &program.parameters)
        {
            return Err(invalid());
        }
        Ok(())
    }
}
