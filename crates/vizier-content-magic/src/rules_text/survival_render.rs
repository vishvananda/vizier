//! Decode the ordinary second-main trigger and its independently owned effects.
use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, source_subject, target_phrase};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, SourceTapCondition,
    TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_rules::{ActionKind, ProposalKind, RegionKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("second main tapped trigger");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::SecondMainPhase)
        || trigger.subject != TriggerSubject::Any
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.source_tap_condition != SourceTapCondition::Tapped
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if super::artifact_animation_render::mechanic_name(catalog, ability) == Some("trigger.survival")
    {
        output.text("Survival — ");
    }
    output.text("At the beginning of your second main phase, if ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" is tapped, ");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let decoder = ProgramDecoder::new(program)?;
    if decoder
        .action(ActionKind::ManifestFromInspectedLibraryTop)
        .is_ok()
    {
        decoder.require_action(ActionKind::ManifestFromInspectedLibraryTop)?;
        output.text("manifest dread.");
        if reminder {
            output.text(" (Look at the top two cards of your library. Put one onto the battlefield face down as a 2/2 creature and the other into your graveyard. Turn it face up any time for its mana cost if it's a creature card.)");
        }
    } else if let Some(choice) = crate::decode_region_card_selection(program) {
        if choice.source != RegionKind::Hand
            || choice.destination != RegionKind::Battlefield
            || choice.card_types != 0x1f
        {
            return Err(invalid());
        }
        output.text("you may put a permanent card from your hand onto the battlefield.");
    } else if !ability.targets.is_empty() && decoder.proposal(ProposalKind::CounterChange).is_ok() {
        let [target] = ability.targets.as_slice() else {
            return Err(invalid());
        };
        let [subject, _, count] = decoder.proposal(ProposalKind::CounterChange)? else {
            return Err(invalid());
        };
        decoder.require_validated_target(*subject)?;
        let change = decoder.counter_change()?;
        let count = decoder.integer(*count)?;
        if count < 1 || target.minimum != 1 || target.maximum != 1 {
            return Err(invalid());
        }
        output.text("put ");
        if count == 1 {
            output.text(super::fragments::counter_indefinite_article(change.counter));
        } else {
            output.token(RulesTextToken::Number(NumberToken {
                expression: crate::NumberExpr::Constant(count),
                style: NumberStyle::Digits,
            }));
            output.text(" ");
        }
        output.token(RulesTextToken::Counter(change.counter));
        output.text(if count == 1 {
            " on target "
        } else {
            "s on target "
        });
        output.extend(target_phrase(catalog, target)?);
        output.text(".");
    } else {
        output.extend(super::source_trigger_effect_render::render(
            catalog, ability,
        )?);
    }
    Ok(output.finish())
}
