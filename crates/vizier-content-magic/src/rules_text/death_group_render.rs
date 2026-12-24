//! Shared wording for grouped death observations with one use per turn.

use crate::{
    AbilityDefinition, AbilityTrait, DefinitionCatalog, TargetPredicate, TriggerControllerScope,
    TriggerSubject, ZoneChangeReasonFilter,
    nontoken_death_filter::{NontokenDeathFilter, decode},
};

use super::fragments::TokenBuilder;
use super::token::RulesTextErrorKind;

pub(super) fn append_prefix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<bool, RulesTextErrorKind> {
    let Some(trigger) = ability.trigger.as_ref() else {
        return Ok(false);
    };
    if !ability.traits.contains(&AbilityTrait::TriggerOnceEachTurn)
        || !trigger
            .event
            .observes_battlefield_death(trigger.from_zone, trigger.to_zone)
        || trigger.subject != TriggerSubject::Any
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
    {
        return Ok(false);
    }
    let invalid = || RulesTextErrorKind::InvalidProgramShape("death group observer");
    let filter = trigger.object_filter.as_ref().ok_or_else(invalid)?;
    let nontoken = decode(filter);
    let subtypes;
    let types;
    match nontoken.as_ref() {
        Some(NontokenDeathFilter::Permanent) => {
            types = &[][..];
            subtypes = &[][..];
        }
        Some(NontokenDeathFilter::CardType(kind)) => {
            types = std::slice::from_ref(kind);
            subtypes = &[][..];
        }
        Some(NontokenDeathFilter::Subtype(kind)) => {
            types = &[][..];
            subtypes = std::slice::from_ref(kind);
        }
        None => match filter {
            TargetPredicate::Permanent => {
                types = &[][..];
                subtypes = &[][..];
            }
            TargetPredicate::PermanentTypes(kinds) => {
                types = kinds.as_slice();
                subtypes = &[][..];
            }
            TargetPredicate::PermanentSubtypes(kinds) => {
                types = &[][..];
                subtypes = kinds.as_slice();
            }
            _ => return Err(invalid()),
        },
    }
    output.text("Whenever one or more ");
    if trigger.exclude_source {
        output.text("other ");
    }
    if nontoken.is_some() {
        output.text("nontoken ");
    }
    if types.is_empty() && subtypes.is_empty() {
        output.text("permanents");
    }
    let mut die = !subtypes.is_empty();
    for (index, kind) in types.iter().enumerate() {
        if index != 0 {
            output.text(" or ");
        }
        let name = &catalog
            .registries
            .card_types
            .get(*kind)
            .ok_or_else(invalid)?
            .external_id;
        die |= name == "Creature";
        output.text(super::subtype_plural::plural(&name.to_ascii_lowercase()));
    }
    for (index, kind) in subtypes.iter().enumerate() {
        if index != 0 {
            output.text(" or ");
        }
        let term = catalog.registries.subtypes.get(*kind).ok_or_else(invalid)?;
        output.text(super::subtype_plural::plural(&term.external_id));
    }
    output.text(match trigger.controller_scope {
        TriggerControllerScope::Any => "",
        TriggerControllerScope::SourceController => " you control",
        TriggerControllerScope::OpponentOfSourceController => " an opponent controls",
        _ => return Err(invalid()),
    });
    output.text(if die {
        " die"
    } else {
        " are put into a graveyard from the battlefield"
    });
    Ok(true)
}
