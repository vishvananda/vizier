use crate::{
    AbilitySource, DefinitionCatalog, PermanentType, StaticDamageCondition, StaticDamageOutcome,
    StaticDamageRecipient, StaticDamageSource,
};

use super::super::fragments::{TokenBuilder, attached_subject, object_subject};
use super::super::token::{RulesTextErrorKind, RulesTextToken};

#[cfg(test)]
#[path = "static_damage_render_tests.rs"]
pub(super) mod tests;

#[cfg(test)]
pub(in crate::rules_text) fn assert_unrestricted_attached_object_prevention_renders_both_directions()
 {
    tests::assert_unrestricted_attached_object_prevention_renders_both_damage_directions();
}

pub(super) fn render_damage_interception(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    source: &StaticDamageSource,
    recipient: StaticDamageRecipient,
    condition: StaticDamageCondition,
    outcome: StaticDamageOutcome,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let source_text = damage_source_text(source)?;
    match (recipient, condition, outcome) {
        (
            StaticDamageRecipient::Controller,
            StaticDamageCondition::Always,
            StaticDamageOutcome::ControllerLifeFloor { minimum },
        ) if source == &StaticDamageSource::Any => Ok(vec![RulesTextToken::Text(format!(
            "Damage that would reduce your life total to less than {minimum} reduces it to {minimum} instead."
        ))]),
        (
            StaticDamageRecipient::Controller,
            StaticDamageCondition::SourceUntapped,
            StaticDamageOutcome::RedirectToSource,
        ) => {
            let source_text = match source {
                StaticDamageSource::PermanentTypes(permanent_types)
                | StaticDamageSource::BattlefieldTypes(permanent_types)
                    if permanent_types == &[PermanentType::Artifact] =>
                {
                    "artifacts"
                }
                _ => &source_text,
            };
            Ok(vec![RulesTextToken::Text(format!(
                "As long as this creature is untapped, all damage that would be dealt to you by {source_text} is dealt to this creature instead."
            ))])
        }
        (
            StaticDamageRecipient::Controller,
            StaticDamageCondition::Always,
            StaticDamageOutcome::RedirectToSourceController,
        ) if matches!(
            source,
            StaticDamageSource::ChosenColorSpells(card_types)
                if card_types == &[
                    crate::StaticDamageCardType::Instant,
                    crate::StaticDamageCardType::Sorcery,
                ]
        ) => Ok(vec![RulesTextToken::Text(
            "If an instant or sorcery spell of the chosen color would deal damage to you, it deals that damage to its controller instead.".to_owned(),
        )]),
        (
            StaticDamageRecipient::ControllerAndOtherPermanents,
            StaticDamageCondition::Always,
            StaticDamageOutcome::RedirectToSource,
        ) if source == &StaticDamageSource::Any => Ok(vec![RulesTextToken::Text(
            "All damage that would be dealt to you and other permanents you control is dealt to this creature instead.".to_owned(),
        )]),
        (
            StaticDamageRecipient::Controller,
            StaticDamageCondition::Always,
            StaticDamageOutcome::RedirectToAttachedObject,
        ) if source == &StaticDamageSource::Any => {
            let mut output = TokenBuilder::default();
            output.text("All damage that would be dealt to you is dealt to ");
            output.extend(attached_subject(catalog, face, false)?);
            output.text(" instead.");
            Ok(output.finish())
        }
        (
            StaticDamageRecipient::AttachedObject,
            StaticDamageCondition::Always,
            StaticDamageOutcome::RedirectToAttachedObjectController,
        ) if source == &StaticDamageSource::Any => {
            let mut output = TokenBuilder::default();
            output.text("All damage that would be dealt to ");
            output.extend(attached_subject(catalog, face, false)?);
            output.text(" is dealt to its controller instead.");
            Ok(output.finish())
        }
        (
            StaticDamageRecipient::ControllerCreatures,
            StaticDamageCondition::Always,
            StaticDamageOutcome::Prevent,
        ) if source == &StaticDamageSource::Any => Ok(vec![RulesTextToken::Text(
            "Prevent all damage that would be dealt to creatures you control.".to_owned(),
        )]),
        (
            StaticDamageRecipient::SourceAndCreaturesBandedWithSource,
            StaticDamageCondition::SourceAttacking,
            StaticDamageOutcome::Prevent,
        ) => Ok(vec![RulesTextToken::Text(format!(
            "As long as this creature is attacking, prevent all damage {source_text} would deal to this creature and to creatures banded with this creature."
        ))]),
        (
            StaticDamageRecipient::AttachedObject,
            StaticDamageCondition::Always,
            StaticDamageOutcome::Prevent,
        ) => {
            let mut output = TokenBuilder::default();
            output.text("Prevent all damage that would be dealt to ");
            output.extend(attached_subject(catalog, face, false)?);
            if source != &StaticDamageSource::Any {
                output.text(format!(" by {source_text}"));
            }
            output.text(".");
            Ok(output.finish())
        }
        (
            StaticDamageRecipient::AttachedObjectAndSource,
            StaticDamageCondition::Always,
            StaticDamageOutcome::Prevent,
        ) if source == &StaticDamageSource::Any => {
            Ok(render_unrestricted_attached_object_and_source_prevention(
                attached_subject(catalog, face, false)?,
            ))
        }
        (
            StaticDamageRecipient::AttachedObjectAndSource,
            StaticDamageCondition::CombatOnly,
            StaticDamageOutcome::Prevent,
        ) => {
            let mut output = TokenBuilder::default();
            output.text("Prevent all combat damage that would be dealt to and dealt by ");
            output.extend(attached_subject(catalog, face, false)?);
            output.text(".");
            Ok(output.finish())
        }
        (
            StaticDamageRecipient::Source,
            StaticDamageCondition::Always,
            StaticDamageOutcome::Prevent,
        ) => {
            let mut output = TokenBuilder::default();
            output.text("Prevent all damage that would be dealt to ");
            output.extend(object_subject(catalog, face, false));
            output.text(format!(" by {source_text}."));
            Ok(output.finish())
        }
        (
            StaticDamageRecipient::Controller,
            StaticDamageCondition::Always,
            StaticDamageOutcome::Prevent,
        ) if source == &StaticDamageSource::Any => Ok(vec![RulesTextToken::Text(
            "Prevent all damage that would be dealt to you.".to_owned(),
        )]),
        (
            StaticDamageRecipient::All,
            StaticDamageCondition::CombatOnly,
            StaticDamageOutcome::Prevent,
        ) if source == &StaticDamageSource::AttachedObject => {
            let mut output = TokenBuilder::default();
            output.text("Prevent all combat damage that would be dealt by ");
            output.extend(attached_subject(catalog, face, false)?);
            output.text(".");
            Ok(output.finish())
        }
        (
            StaticDamageRecipient::All,
            StaticDamageCondition::Always,
            StaticDamageOutcome::Prevent,
        ) if source == &StaticDamageSource::AttachedObject => Ok(
            render_unrestricted_damage_by_attached_object(attached_subject(catalog, face, false)?),
        ),
        (
            StaticDamageRecipient::All,
            StaticDamageCondition::Always,
            StaticDamageOutcome::Prevent,
        ) => Ok(vec![RulesTextToken::Text(format!(
            "Prevent all damage that would be dealt by {source_text}."
        ))]),
        _ => Err(RulesTextErrorKind::InvalidProgramShape(
            "renderable static damage interception",
        )),
    }
}

fn render_unrestricted_attached_object_and_source_prevention(
    attached: Vec<RulesTextToken>,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text("Prevent all damage that would be dealt to and dealt by ");
    output.extend(attached);
    output.text(".");
    output.finish()
}

fn render_unrestricted_damage_by_attached_object(
    attached: Vec<RulesTextToken>,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text("Prevent all damage that would be dealt by ");
    output.extend(attached);
    output.text(".");
    output.finish()
}

fn damage_source_text(source: &StaticDamageSource) -> Result<String, RulesTextErrorKind> {
    match source {
        StaticDamageSource::Any => Ok("any source".to_owned()),
        StaticDamageSource::ChosenColor => Ok("sources of the chosen color".to_owned()),
        StaticDamageSource::LastChosenColor => Ok("sources of the last chosen color".to_owned()),
        StaticDamageSource::AttachedObject => Ok("enchanted permanent".to_owned()),
        StaticDamageSource::UnblockedCreature => Ok("unblocked creatures".to_owned()),
        StaticDamageSource::Subtype(subtype) | StaticDamageSource::BattlefieldSubtype(subtype)
            if !subtype.trim().is_empty() =>
        {
            Ok(format!("{subtype}s"))
        }
        StaticDamageSource::PermanentTypes(permanent_types)
            if permanent_types == &[PermanentType::Artifact] =>
        {
            Ok("artifact sources".to_owned())
        }
        StaticDamageSource::BattlefieldTypes(permanent_types)
            if permanent_types == &[PermanentType::Artifact] =>
        {
            Ok("artifacts".to_owned())
        }
        StaticDamageSource::PermanentTypes(permanent_types)
        | StaticDamageSource::BattlefieldTypes(permanent_types)
            if permanent_types == &[PermanentType::Creature] =>
        {
            Ok("creatures".to_owned())
        }
        StaticDamageSource::PermanentTypes(permanent_types)
        | StaticDamageSource::BattlefieldTypes(permanent_types)
            if permanent_types == &[PermanentType::Artifact, PermanentType::Creature] =>
        {
            Ok("artifact creatures".to_owned())
        }
        StaticDamageSource::ChosenColorSpells(_) => Ok("spells of the chosen color".to_owned()),
        StaticDamageSource::CardTypes(card_types)
            if card_types
                == &[
                    crate::StaticDamageCardType::Instant,
                    crate::StaticDamageCardType::Sorcery,
                ] =>
        {
            Ok("instant and sorcery spells".to_owned())
        }
        _ => Err(RulesTextErrorKind::InvalidProgramShape(
            "renderable static damage source",
        )),
    }
}
