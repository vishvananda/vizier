//! Rules-text prefix for the checked nontoken departure selector.

use crate::nontoken_death_filter::{NontokenDeathFilter, decode};
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TermCase,
    TriggerControllerScope, TriggerEventKind, TriggerObservationCondition, TriggerSubject,
    ZoneChangeReasonFilter,
};

use crate::rules_text::fragments::source_subject;

use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(in crate::rules_text) fn append_prefix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<bool, RulesTextErrorKind> {
    let Some(trigger) = ability.trigger.as_ref() else {
        return Ok(false);
    };
    let Some(filter) = trigger.object_filter.as_ref().and_then(decode) else {
        return Ok(false);
    };
    if crate::rules_text::death_group_render::append_prefix(output, catalog, ability)? {
        return Ok(true);
    }
    let source_union = trigger.subject == TriggerSubject::SourceOrMatching;
    let own_graveyard =
        trigger.observation_condition == Some(TriggerObservationCondition::ToSourceControllersZone);
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || !matches!(
            trigger.subject,
            TriggerSubject::Any | TriggerSubject::SourceOrMatching
        )
        || !matches!(
            trigger.controller_scope,
            TriggerControllerScope::Any | TriggerControllerScope::SourceController
        )
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.additional_events.is_empty()
        || (trigger.observation_condition.is_some() && !own_graveyard)
        || (source_union && (trigger.exclude_source || own_graveyard))
        || (own_graveyard && trigger.controller_scope != TriggerControllerScope::Any)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "nontoken death trigger",
        ));
    }

    output.text("Whenever ");
    if source_union {
        output.extend(source_subject(catalog, face, ability, false));
        output.text(" or ");
    }
    output.text(if source_union || trigger.exclude_source {
        "another nontoken "
    } else {
        "a nontoken "
    });
    let graveyard = match filter {
        NontokenDeathFilter::Permanent => {
            output.text("permanent");
            true
        }
        NontokenDeathFilter::CardType(kind) => {
            output.token(RulesTextToken::CardType(kind, TermCase::Lowercase));
            catalog.registries.card_types.id_for("Artifact") == Some(kind)
        }
        NontokenDeathFilter::Subtype(kind) => {
            output.token(RulesTextToken::Subtype(kind, TermCase::Canonical));
            false
        }
    };
    if trigger.controller_scope == TriggerControllerScope::SourceController {
        output.text(" you control");
    }
    output.text(if own_graveyard {
        " is put into your graveyard from the battlefield"
    } else if graveyard {
        " is put into a graveyard from the battlefield"
    } else {
        " dies"
    });
    Ok(true)
}
