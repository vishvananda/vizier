//! Decode the cast qualification and delegate its ordinary instructions.
use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, target_phrase};
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, SourceTapCondition, TargetChooser,
    TargetGroupDefinition, TargetPredicate, TriggerControllerScope, TriggerEventKind,
    TriggerObservationCondition, TriggerSubject,
};
use vizier_rules::{Operation, ProposalKind, SelectorKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("cast targeting permanent trigger");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let Some(TargetPredicate::SpellTypes(types)) = &trigger.object_filter else {
        return Err(invalid());
    };
    let mut names = types
        .iter()
        .map(|id| {
            catalog
                .registries
                .card_types
                .get(*id)
                .map(|entry| entry.external_id.as_str())
        })
        .collect::<Vec<_>>();
    names.sort();
    let Some(TriggerObservationCondition::SpellTargetsPermanentTypes(target_types)) =
        &trigger.observation_condition
    else {
        return Err(invalid());
    };
    if names != [Some("Instant"), Some("Sorcery")]
        || target_types.len() != 1
        || trigger.event != TriggerEventKind::SpellCast
        || !trigger.additional_events.is_empty()
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.step.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let decoder = ProgramDecoder::new(program)?;
    let mut effect =
        if !ability.targets.is_empty() && decoder.proposal(ProposalKind::CounterChange).is_ok() {
            super::misc_render::render_counter_change(catalog, face, ability)?
        } else if program.operations.iter().any(|op| {
            matches!(
                op,
                Operation::Select {
                    selector: SelectorKind::PlayersInTurnOrder,
                    ..
                }
            )
        }) {
            super::group_life_loss_render::render(catalog, face, ability)?
        } else {
            super::source_trigger_effect_render::render(catalog, ability)?
        };
    match effect.first_mut().ok_or_else(invalid)? {
        RulesTextToken::Text(text) => text
            .get_mut(..1)
            .ok_or_else(invalid)?
            .make_ascii_lowercase(),
        RulesTextToken::PlayerReference(_, case) => *case = TermCase::Lowercase,
        _ => return Err(invalid()),
    }
    let mut output = TokenBuilder::default();
    if super::artifact_animation_render::mechanic_name(catalog, ability) == Some("trigger.repartee")
    {
        output.text("Repartee — ");
    }
    output.text("Whenever you cast an instant or sorcery spell that targets a ");
    let target = TargetGroupDefinition {
        maximum_source_counter: None,
        predicate: TargetPredicate::PermanentTypes(target_types.clone()),
        distinct: true,
        chooser: TargetChooser::AbilityController,
        minimum: 1,
        maximum: 1,
    };
    output.extend(target_phrase(catalog, &target)?);
    output.text(", ");
    output.extend(effect);
    Ok(output.finish())
}
