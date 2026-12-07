//! Reconstruct modular from its typed entry/death pair, never from source text.
use super::token::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefId, AbilityKind, AbilityTrait, AbilityZone, CounterKind, DefinitionCatalog,
    StaticOperation, TargetPredicate, TriggerEventKind, TriggerSubject,
};

pub(super) fn render_group(
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    if !ids.iter().any(|id| {
        catalog.ability(*id).is_some_and(|ability| {
            super::artifact_animation_render::mechanic_name(catalog, ability)
                == Some("keyword.modular.entry")
        })
    }) {
        return Ok(None);
    }
    let invalid = || RulesTextErrorKind::InvalidProgramShape("modular entry/death contract");
    let mut tokens = Vec::new();
    let (pairs, remainder) = ids.as_chunks::<2>();
    for pair in pairs {
        let entry = catalog.ability(pair[0]).ok_or_else(invalid)?;
        let death = catalog.ability(pair[1]).ok_or_else(invalid)?;
        if entry.owner != death.owner
            || entry.kind != AbilityKind::Static
            || death.kind != AbilityKind::Triggered
            || super::artifact_animation_render::mechanic_name(catalog, entry)
                != Some("keyword.modular.entry")
            || super::artifact_animation_render::mechanic_name(catalog, death)
                != Some("keyword.modular.death")
            || entry.active_zones.zones != [AbilityZone::Battlefield]
            || death.active_zones.zones != [AbilityZone::Battlefield]
            || entry.activation.is_some()
            || death.activation.is_some()
            || !death.traits.contains(&AbilityTrait::OptionalResolution)
        {
            return Err(invalid());
        }
        let entry_program = catalog
            .program(entry.programs.replacement.ok_or_else(invalid)?)
            .ok_or_else(invalid)?;
        let entry_text =
            match crate::decode_static_operation(entry_program).map_err(|_| invalid())? {
                StaticOperation::EntersWithCounters {
                    counter: CounterKind::PlusOnePlusOne,
                    count,
                } => format!(" {count}"),
                StaticOperation::EntersWithManaColorsCounters {
                    counter: CounterKind::PlusOnePlusOne,
                } => "—Sunburst".to_owned(),
                _ => return Err(invalid()),
            };
        let program = catalog
            .program(death.programs.resolution.ok_or_else(invalid)?)
            .ok_or_else(invalid)?;
        if crate::source_counter_transfer::decode(program) != Some(CounterKind::PlusOnePlusOne) {
            return Err(invalid());
        }
        let trigger = death.trigger.as_ref().ok_or_else(invalid)?;
        if trigger.event != TriggerEventKind::ZoneChange
            || trigger.subject != TriggerSubject::Source
            || trigger.from_zone != Some(AbilityZone::Battlefield)
            || trigger.to_zone != Some(AbilityZone::Graveyard)
            || trigger.controller_scope != crate::TriggerControllerScope::Any
            || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
            || trigger.source_tap_condition != crate::SourceTapCondition::Any
            || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
            || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
            || trigger.step.is_some()
            || !trigger.additional_events.is_empty()
            || trigger.object_filter.is_some()
            || trigger.intervening_condition.is_some()
            || trigger.observation_condition.is_some()
            || trigger.exclude_source
            || !trigger.captures.is_empty()
            || trigger.condition_program.is_some()
            || death.resolution_payment.is_some()
            || death.resolution_object_choice.is_some()
        {
            return Err(invalid());
        }
        let [target] = death.targets.as_slice() else {
            return Err(invalid());
        };
        if target.minimum != 1
            || target.maximum != 1
            || target.chooser != crate::TargetChooser::AbilityController
            || target.predicate
                != (TargetPredicate::PermanentCharacteristics {
                    required_types: vec![
                        catalog
                            .registries
                            .card_types
                            .id_for("Artifact")
                            .ok_or_else(invalid)?,
                        catalog
                            .registries
                            .card_types
                            .id_for("Creature")
                            .ok_or_else(invalid)?,
                    ],
                    required_supertypes: Vec::new(),
                    required_subtypes: Vec::new(),
                    required_keywords: Vec::new(),
                    required_colors: Vec::new(),
                    excluded_types: Vec::new(),
                    excluded_colors: Vec::new(),
                    excluded_supertypes: Vec::new(),
                    excluded_subtypes: Vec::new(),
                    excluded_keywords: Vec::new(),
                    controller: crate::TargetControllerRelation::Any,
                    owner: crate::TargetOwnerRelation::Any,
                    nontoken: false,
                    attacking: None,
                    exclude_source: false,
                    comparisons: Vec::new(),
                })
        {
            return Err(invalid());
        }
        let keyword = if tokens.is_empty() {
            "Modular"
        } else {
            "modular"
        };
        if !tokens.is_empty() {
            tokens.push(RulesTextToken::Text(", ".to_owned()));
        }
        tokens.push(RulesTextToken::Text(format!("{keyword}{entry_text}")));
    }
    if !remainder.is_empty() {
        return Err(invalid());
    }
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens,
    }))
}
