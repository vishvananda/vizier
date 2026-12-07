//! Render celebration from the typed controller guard and ordinary effect.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{Operation, ProgramKind};
fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("celebration entry guard")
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
        .starts_with("celebration.");
    let mut tokens = if let Some(trigger) = &ability.trigger {
        let condition = trigger
            .condition_program
            .and_then(|id| catalog.program(id))
            .ok_or_else(invalid)?;
        let [controller] = condition.parameters.as_slice() else {
            return Err(invalid());
        };
        let (yes, no) = guard(&condition.operations, *controller).ok_or_else(invalid)?;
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
        super::morbid_render::trigger_tokens(catalog, face, &ordinary)?
    } else {
        return Err(invalid());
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
            ", if two or more nonland permanents entered the battlefield under your control this turn, ",
            1,
        );
    }
    if word {
        tokens.insert(0, RulesTextToken::Text("Celebration — ".to_owned()));
    }
    Ok(tokens)
}

fn guard(
    operations: &[Operation],
    controller: vizier_rules::Register,
) -> Option<(&[Operation], &[Operation])> {
    let [
        Operation::Query {
            out,
            kind: vizier_rules::QueryKind::PlayerCelebration,
            inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    (inputs.as_slice() == [controller] && out == condition)
        .then_some((then_operations, else_operations))
}

pub(super) fn static_condition(
    condition: &crate::PermanentSetCondition,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    (condition.quantifier == crate::PermanentSetQuantifier::SourceControllerCelebration).then(|| {
        if condition.predicate != crate::PermanentSetPredicate::default() || condition.negated { return Err(invalid()); }
        Ok(vec![RulesTextToken::Text("two or more nonland permanents entered the battlefield under your control this turn".to_owned())])
    })
}
