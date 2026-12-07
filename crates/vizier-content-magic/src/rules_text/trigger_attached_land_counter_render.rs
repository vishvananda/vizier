use vizier_rules::ProgramKind;

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, DefinitionCatalog, NumberExpr,
    SourceTapCondition, TargetPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};

use super::super::decode::ProgramDecoder;
use super::super::fragments::{
    TokenBuilder, attached_target_card_type, counter_indefinite_article,
};
use super::super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached-land counter trigger",
        ))?;
    let land = attached_target_card_type(catalog, face)?;
    if !super::super::trigger_destroy_damage_render::unqualified_attachment_axes(ability)
        || catalog.registries.card_types.id_for("Land") != Some(land)
        || ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::PermanentTapped
        || trigger.step.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || !trigger.additional_events.is_empty()
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![land]))
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::AttachedObject
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || ability.activation.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-land counter trigger axes",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached-land counter resolution",
        ))?;
    if program.kind != ProgramKind::TriggerResolution {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-land counter trigger-resolution program",
        ));
    }
    let change = ProgramDecoder::new(program)?.counter_change()?;
    if change.amount != Some(NumberExpr::Constant(-1))
        || change.maximum_total.is_some()
        || change.history_count
        || change.target_mana_value
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "remove one named counter from the Aura",
        ));
    }

    Ok(counter_clause(land, change.counter, false))
}

fn counter_clause(
    land: crate::CardTypeId,
    counter: crate::CounterKind,
    include_upkeep: bool,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text(if include_upkeep {
        "At the beginning of your upkeep and whenever enchanted "
    } else {
        "Whenever enchanted "
    });
    output.token(RulesTextToken::CardType(land, TermCase::Lowercase));
    output.text(" becomes tapped, remove ");
    output.text(counter_indefinite_article(counter));
    output.token(RulesTextToken::Counter(counter));
    output.text(" from this Aura.");
    output.finish()
}

pub(super) fn render_group(
    renderer: &super::super::RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    ids: &[crate::AbilityDefId],
) -> Result<Option<super::super::RulesTextBlock>, RulesTextErrorKind> {
    let [upkeep_id, tap_id] = ids else {
        return Ok(None);
    };
    let upkeep = catalog
        .ability(*upkeep_id)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    let tap = catalog
        .ability(*tap_id)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    let mechanic = |ability: &AbilityDefinition| {
        super::super::artifact_animation_render::mechanic_name(catalog, ability)
    };
    if mechanic(upkeep) != Some("trigger.upkeep_source_counter_removal")
        || mechanic(tap) != Some("trigger.attached_land_tap_source_counter_removal")
    {
        return Ok(None);
    }
    let invalid = || {
        RulesTextErrorKind::InvalidProgramShape("combined upkeep and attached-land counter removal")
    };
    if upkeep.owner != tap.owner
        || upkeep.ordinal != tap.ordinal
        || upkeep.kind != AbilityKind::Triggered
        || !super::super::trigger_destroy_damage_render::unqualified_attachment_axes(upkeep)
        || upkeep.active_zones.zones != [crate::AbilityZone::Battlefield]
        || tap.active_zones.zones != [crate::AbilityZone::Battlefield]
        || upkeep.trigger.as_deref()
            != Some(&crate::TriggerDefinition {
                event: TriggerEventKind::StepOrPhase,
                additional_events: Vec::new(),
                step: Some(crate::TriggerStep::Upkeep),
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
                subject: TriggerSubject::Any,
                captures: Vec::new(),
                observation_condition: None,
            })
    {
        return Err(invalid());
    }
    let face = renderer
        .ability_source(tap.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    render(catalog, face, tap)?;
    renderer.render_ability(upkeep)?;
    let decode = |ability: &AbilityDefinition| {
        let program = ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .ok_or_else(invalid)?;
        ProgramDecoder::new(program)?.counter_change()
    };
    let up_change = decode(upkeep)?;
    let tap_change = decode(tap)?;
    if up_change.counter != tap_change.counter
        || up_change.amount != Some(NumberExpr::Constant(-1))
        || up_change.maximum_total.is_some()
        || up_change.history_count
        || up_change.target_mana_value
    {
        return Err(invalid());
    }
    Ok(Some(super::super::RulesTextBlock {
        source: super::super::RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens: counter_clause(
            attached_target_card_type(catalog, face)?,
            up_change.counter,
            true,
        ),
    }))
}
