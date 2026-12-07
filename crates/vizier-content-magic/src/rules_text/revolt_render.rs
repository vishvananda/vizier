//! Render revolt or disappear from their shared typed controller guard.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, StaticOperation};
use vizier_rules::{Operation, ProgramKind};
fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("revolt departure guard")
}
pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mechanic = &catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or_else(invalid)?
        .external_id;
    let mut tokens = if let Some(trigger) = &ability.trigger {
        let condition = trigger
            .condition_program
            .and_then(|id| catalog.program(id))
            .ok_or_else(invalid)?;
        let [controller] = condition.parameters.as_slice() else {
            return Err(invalid());
        };
        let (yes, no) = crate::static_program::revolt::guard(&condition.operations, *controller)
            .ok_or_else(invalid)?;
        if condition.kind != ProgramKind::TriggerCondition
            || !yes.is_empty()
            || !matches!(no, [Operation::Fail { code: 1 }])
        {
            return Err(invalid());
        }
        let mut ordinary = ability.clone();
        ordinary
            .trigger
            .as_mut()
            .ok_or_else(invalid)?
            .condition_program = None;
        super::morbid_render::trigger_tokens(catalog, face, &ordinary)
            .or_else(|_| {
                super::trigger_dynamic_render::render_counter_trigger(catalog, face, &ordinary)
            })
            .or_else(|_| super::trigger_entry_effect_render::render(catalog, face, &ordinary))?
    } else {
        let program = ability
            .programs
            .replacement
            .and_then(|id| catalog.program(id))
            .ok_or_else(invalid)?;
        let StaticOperation::EntersWithCountersIfControllerPermanentLeftThisTurn { counter, count } =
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
            + " if a permanent left the battlefield under your control this turn.";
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
        *comma = comma.replacen(
            ", ",
            ", if a permanent left the battlefield under your control this turn, ",
            1,
        );
    }
    let word = if mechanic.starts_with("disappear.") {
        Some("Disappear — ")
    } else if mechanic.starts_with("revolt.") {
        Some("Revolt — ")
    } else {
        None
    };
    if let Some(word) = word {
        tokens.insert(0, RulesTextToken::Text(word.to_owned()));
    }
    Ok(tokens)
}
