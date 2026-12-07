use super::super::token::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
};
use super::{CanonicalAbility, RulesTextRenderer};
use crate::{
    AbilityDefinition, AbilityZone, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use std::fmt::Write;
use vizier_rules::ValueType;
impl RulesTextRenderer<'_> {
    pub(super) fn render_casualty(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let invalid =
            || RulesTextErrorKind::InvalidProgramShape("casualty cast trigger and spell copy");
        let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
        let power = match trigger.intervening_condition {
            Some(crate::TriggerConditionDefinition::SourceCasualtyPaid(power)) => power.to_string(),
            Some(crate::TriggerConditionDefinition::SourceCasualtyVariablePaid) => "X".to_owned(),
            _ => return Err(invalid()),
        };
        let program = ability
            .programs
            .resolution
            .and_then(|id| self.catalog.program(id))
            .ok_or_else(invalid)?;
        let loyalty_x = *program == crate::casualty::copy_with_loyalty_x_program();
        if canonical.kind != crate::AbilityKind::Triggered
            || trigger.controller_scope != TriggerControllerScope::SourceController
            || trigger.subject != TriggerSubject::Source
            || trigger.exclude_source
            || trigger.object_filter.is_some()
            || trigger.step.is_some()
            || trigger.from_zone.is_some()
            || trigger.to_zone.is_some()
            || !trigger.additional_events.is_empty()
            || trigger.observation_condition.is_some()
            || trigger.condition_program.is_some()
            || !ability.targets.is_empty()
            || trigger.event != TriggerEventKind::SpellCast
            || !trigger.captures.is_empty()
            || ability.active_zones.zones != [AbilityZone::Stack]
            || program
                .parameters
                .iter()
                .map(|p| p.value_type)
                .ne([ValueType::Object])
            || (!loyalty_x && *program != crate::casualty::copy_program())
            || (loyalty_x && power != "X")
        {
            return Err(invalid());
        }
        let mut text = format!("Casualty {power}");
        if loyalty_x {
            text.push_str(". The copy isn't legendary and has starting loyalty X.");
        }
        if self.reminder_policy == ReminderPolicy::Standard {
            write!(text, " (As you cast this spell, you may sacrifice a creature with power {power} or greater. When you do, copy this spell and you may choose a new target for the copy.)").expect("writing to a string");
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: vec![RulesTextToken::Text(text)],
        })
    }
}
