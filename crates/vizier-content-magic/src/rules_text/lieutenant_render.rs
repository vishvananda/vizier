//! Decode the commander guard independently of the printed ability word.
use super::fragments::TokenBuilder;
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, PermanentSetPredicate,
    PermanentSetQuantifier,
};
use vizier_rules::{Operation, ProgramKind, QueryKind, ValueType};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("commander control guard")
}
fn labelled(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|mechanic| {
            matches!(
                mechanic.external_id.as_str(),
                "lieutenant.trigger" | "continuous.lieutenant"
            )
        })
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = trigger
        .condition_program
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [source, controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::Query {
            out: holds,
            kind: QueryKind::PlayerControlsOwnCommander,
            inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::TriggerCondition
        || !program.captures.is_empty()
        || source.value_type != ValueType::Object
        || controller.value_type != ValueType::Player
        || holds.value_type != ValueType::Bool
        || inputs.as_slice() != [*controller]
        || condition != holds
        || !then_operations.is_empty()
        || !matches!(else_operations.as_slice(), [Operation::Fail { code: 1 }])
    {
        return Err(invalid());
    }
    let mut ordinary = ability.clone();
    ordinary
        .trigger
        .as_mut()
        .ok_or_else(invalid)?
        .condition_program = None;
    let mut output = TokenBuilder::default();
    if labelled(catalog, ability) {
        output.text("Lieutenant — ");
    }
    super::trigger_render::append_simple_trigger_prefix(
        &mut output,
        catalog,
        face,
        &ordinary,
        ordinary.trigger.as_ref().ok_or_else(invalid)?,
    )?;
    output.text(", if you control your commander, ");
    let resolution = super::misc_render::resolution_program(catalog, ability)?;
    let mut body = if let Ok(loss) = super::opponents_life_loss_render::decode_loss(resolution) {
        vec![RulesTextToken::Text(format!(
            "Each opponent loses {} life.",
            loss.checked_neg().ok_or_else(invalid)?
        ))]
    } else if let Ok(counters) = super::counter_set_render::render(catalog, face, &ordinary) {
        counters
    } else {
        super::numeric_render::render_draw(catalog, face, &ordinary, false)?
    };
    lowercase(&mut body);
    output.extend(body);
    Ok(output.finish())
}

pub(super) fn static_bonus(
    renderer: &super::RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.static_contributions.is_empty() {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if labelled(catalog, ability) {
        output.text("Lieutenant — ");
    }
    output.text("As long as you control your commander, ");
    for (index, contribution) in ability.static_contributions.iter().enumerate() {
        let guard = contribution.condition.as_ref().ok_or_else(invalid)?;
        if guard.quantifier != PermanentSetQuantifier::SourceControllerControlsOwnCommander
            || guard.negated
            || guard.predicate != PermanentSetPredicate::default()
        {
            return Err(invalid());
        }
        let mut ordinary = ability.clone();
        let mut contribution = contribution.clone();
        contribution.condition = None;
        ordinary.static_contributions = vec![contribution];
        let mut tokens =
            super::static_render::render_ordinary_static(renderer, catalog, face, &ordinary)?;
        lowercase(&mut tokens);
        // Join complete independently decoded modifier subjects under one guard.
        let Some(RulesTextToken::Text(last)) = tokens.last_mut() else {
            return Err(invalid());
        };
        *last = last.strip_suffix('.').ok_or_else(invalid)?.to_owned();
        if index > 0 {
            output.text(" and ");
        }
        output.extend(tokens);
    }
    output.text(".");
    Ok(output.finish())
}
fn lowercase(tokens: &mut [RulesTextToken]) {
    for token in tokens {
        match token {
            RulesTextToken::Text(text) if text.is_empty() => continue,
            RulesTextToken::Text(text) => {
                if let Some(letter) = text.get_mut(..1) {
                    letter.make_ascii_lowercase();
                }
            }
            RulesTextToken::CardType(_, case)
            | RulesTextToken::Keyword(_, case)
            | RulesTextToken::Color(_, case)
            | RulesTextToken::PlayerReference(_, case) => *case = super::TermCase::Lowercase,
            _ => {}
        }
        break;
    }
}

pub(super) fn condition(
    condition: &crate::PermanentSetCondition,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    if condition.quantifier != PermanentSetQuantifier::SourceControllerControlsOwnCommander {
        return None;
    }
    if condition.predicate != PermanentSetPredicate::default() {
        return Some(Err(invalid()));
    }
    Some(Ok(vec![RulesTextToken::Text(
        if condition.negated {
            "you don't control your commander"
        } else {
            "you control your commander"
        }
        .to_owned(),
    )]))
}
