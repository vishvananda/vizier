//! Decode the shared death-history guard, then render its ordinary typed effect.
use super::{
    decode::ProgramDecoder,
    fragments::{TokenBuilder, counter_indefinite_article, object_subject},
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, SourceTapCondition,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("morbid death-history guard")
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let word = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or_else(invalid)?
        .external_id
        .starts_with("morbid.");
    let mut tokens = if let Some(trigger) = &ability.trigger {
        let condition = trigger
            .condition_program
            .and_then(|id| catalog.program(id))
            .ok_or_else(invalid)?;
        let (then_ops, else_ops) =
            crate::static_program::death_history::guard(&condition.operations)
                .ok_or_else(invalid)?;
        if condition.kind != ProgramKind::TriggerCondition
            || !then_ops.is_empty()
            || !matches!(else_ops, [Operation::Fail { .. }])
        {
            return Err(invalid());
        }
        let mut ordinary = ability.clone();
        ordinary
            .trigger
            .as_mut()
            .ok_or_else(invalid)?
            .condition_program = None;
        trigger_tokens(catalog, face, &ordinary)?
    } else {
        let program = ability
            .programs
            .replacement
            .and_then(|id| catalog.program(id))
            .ok_or_else(invalid)?;
        if program.kind != ProgramKind::Replacement {
            return Err(invalid());
        }
        let crate::StaticOperation::EntersWithCountersIfCreatureDiedThisTurn { counter, count } =
            crate::decode_static_operation(program).map_err(|_| invalid())?
        else {
            return Err(invalid());
        };
        let mut tokens = super::static_render::render_entry_counters(
            catalog,
            face,
            counter,
            &NumberExpr::Constant(i64::from(count)),
        );
        let Some(RulesTextToken::Text(last)) = tokens.last_mut() else {
            return Err(invalid());
        };
        *last = last.strip_suffix('.').ok_or_else(invalid)?.to_owned()
            + " if a creature died this turn.";
        tokens
    };
    if ability.trigger.is_some() {
        let comma = tokens
            .iter_mut()
            .find_map(|token| match token {
                RulesTextToken::Text(text) if text.contains(", ") => Some(text),
                _ => None,
            })
            .ok_or_else(invalid)?;
        *comma = comma.replacen(", ", ", if a creature died this turn, ", 1);
    }
    if word {
        tokens.insert(0, RulesTextToken::Text("Morbid — ".to_owned()));
    }
    Ok(tokens)
}

pub(super) fn trigger_tokens(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(program)?;
    let mut output = TokenBuilder::default();
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.event == TriggerEventKind::StepOrPhase
        && trigger.step == Some(TriggerStep::End)
        && let Some(counter) = decoder.single_added_source_counter()
    {
        if trigger.subject != TriggerSubject::Any
            || trigger.source_tap_condition != SourceTapCondition::Any
            || trigger.object_filter.is_some()
            || trigger.intervening_condition.is_some()
            || trigger.observation_condition.is_some()
            || !trigger.additional_events.is_empty()
            || !trigger.captures.is_empty()
        {
            return Err(invalid());
        }
        output.text(match trigger.controller_scope {
            TriggerControllerScope::Any => "At the beginning of each end step, put ",
            TriggerControllerScope::SourceController => "At the beginning of your end step, put ",
            _ => return Err(invalid()),
        });
        output.text(counter_indefinite_article(counter));
        output.token(RulesTextToken::Counter(counter));
        output.text(" on ");
        output.extend(object_subject(catalog, face, false));
        output.text(".");
        return Ok(output.finish());
    }
    if decoder.added_mana().is_ok() {
        return super::raid_render::mana_trigger_tokens(catalog, face, ability);
    }
    if let Ok(count) = decoder.optional_draw() {
        output.extend(trigger_prefix(catalog, face, ability, trigger)?);
        output.text(", you may draw ");
        if count == 1 {
            output.text("a card");
        } else {
            output.text(format!("{count} cards"));
        }
        output.text(".");
        return Ok(output.finish());
    }
    if decoder.create_token_count().is_ok() {
        let body = super::morbid_token_render::render_body(catalog, face, ability)?;
        super::trigger_render::append_simple_trigger_prefix(
            &mut output,
            catalog,
            face,
            ability,
            trigger,
        )?;
        output.text(", ");
        let mut body = body;
        if let Some(RulesTextToken::Text(text)) = body.first_mut() {
            text.get_mut(..1)
                .ok_or_else(invalid)?
                .make_ascii_lowercase();
        }
        output.extend(body);
        return Ok(output.finish());
    }
    super::trigger_render::render_source_life_change_trigger(catalog, face, ability)
        .or_else(|_| super::trigger_render::render_simple_trigger(catalog, face, ability))
}

fn trigger_prefix(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    trigger: &TriggerDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    super::trigger_render::append_simple_trigger_prefix(
        &mut output,
        catalog,
        face,
        ability,
        trigger,
    )?;
    let mut prefix = output.finish();
    // Oracle uses "each end step" for a global morbid end-step observer.
    for token in &mut prefix {
        if let RulesTextToken::Text(text) = token {
            *text = text.replace("the end step", "each end step");
        }
    }
    Ok(prefix)
}
