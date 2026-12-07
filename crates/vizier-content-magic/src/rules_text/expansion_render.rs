use vizier_rules::{
    ActionKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind,
    RegionKind, SelectorKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, ExpansionCode,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::token::{RulesTextErrorKind, RulesTextToken, SemanticTokenKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    match ability.kind {
        AbilityKind::Activated => render_activated(catalog, face, ability),
        AbilityKind::Triggered => render_triggered(catalog, ability),
        AbilityKind::Spell | AbilityKind::Static => Err(RulesTextErrorKind::InvalidProgramShape(
            "activated or state-triggered expansion sacrifice",
        )),
    }
}

fn render_activated(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let expansion = decode_sacrifice_program(program, false)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Each nontoken permanent with a name originally printed in the ");
    output.text(expansion_name(expansion)?);
    output.text(" expansion is sacrificed by its controller.");
    output.extend(activation_suffix(
        catalog,
        face,
        ability
            .activation
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "activated expansion sacrifice",
            ))?,
    ));
    Ok(output.finish())
}

fn render_triggered(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "state-triggered expansion sacrifice",
        ))?;
    if trigger.event != TriggerEventKind::StateTrigger
        || trigger.step.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Any
        || !trigger.captures.is_empty()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "canonical state-triggered expansion sacrifice",
        ));
    }
    let Some(crate::TriggerObservationCondition::PermanentSet(condition)) =
        trigger.observation_condition.as_ref()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "expansion-membership observation condition",
        ));
    };
    let resolution_expansion = if crate::captured_set_sacrifice::is_ability(catalog, ability) {
        condition
            .predicate
            .original_expansion
            .ok_or_else(invalid_selector)?
    } else {
        decode_sacrifice_program(resolution_program(catalog, ability)?, true)?
    };
    if condition
        != &(crate::PermanentSetCondition {
            negated: false,
            quantifier: crate::PermanentSetQuantifier::AnyPermanent,
            predicate: crate::PermanentSetPredicate {
                nontoken: true,
                original_expansion: Some(resolution_expansion),
                exclude_source: true,
                ..crate::PermanentSetPredicate::default()
            },
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "matching expansion condition and resolution",
        ));
    }
    Ok(vec![RulesTextToken::Text(format!(
        "Whenever one or more other nontoken permanents with a name originally printed in the {} expansion are on the battlefield, their controllers sacrifice them.",
        expansion_name(resolution_expansion)?
    ))])
}

fn resolution_program<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a Program, RulesTextErrorKind> {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "expansion sacrifice resolution program",
        ))
}

fn decode_sacrifice_program(
    program: &Program,
    exclude_source: bool,
) -> Result<ExpansionCode, RulesTextErrorKind> {
    if !matches!(
        program.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) {
        return Err(invalid_selector());
    }
    let (expansion, selected, remaining) = decode_selector(program, exclude_source)?;
    let [
        Operation::ForEach {
            collection,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ] = remaining
    else {
        return Err(invalid_selector());
    };
    let [
        Operation::AsTarget { out, input },
        Operation::ApplyAction {
            kind: ActionKind::SacrificeObject,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = operations.as_slice()
    else {
        return Err(invalid_selector());
    };
    if *collection != selected || input != item || inputs.as_slice() != [*out] {
        return Err(invalid_selector());
    }
    Ok(expansion)
}

fn decode_selector(
    program: &Program,
    exclude_source: bool,
) -> Result<(ExpansionCode, vizier_rules::Register, &[Operation]), RulesTextErrorKind> {
    let [source] = program.parameters.as_slice() else {
        return Err(invalid_selector());
    };
    if source.value_type != ValueType::Object {
        return Err(invalid_selector());
    }
    let [
        Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::Select {
            out: all,
            selector: SelectorKind::ObjectsInRegion,
            inputs: all_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: nontoken,
            selector: SelectorKind::ObjectsInSetWithoutTokens,
            inputs: nontoken_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstInt {
            out: expansion_register,
            value,
        },
        Operation::Select {
            out: matching,
            selector: SelectorKind::ObjectsInSetWithOriginalExpansion,
            inputs: matching_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        remaining @ ..,
    ] = program.operations.as_slice()
    else {
        return Err(invalid_selector());
    };
    if all_inputs.as_slice() != [*region]
        || nontoken_inputs.as_slice() != [*all]
        || matching_inputs.as_slice() != [*nontoken, *expansion_register]
    {
        return Err(invalid_selector());
    }
    let expansion = u64::try_from(*value)
        .ok()
        .and_then(|raw| ExpansionCode::from_raw(raw).ok())
        .ok_or_else(invalid_selector)?;
    if !exclude_source {
        return Ok((expansion, *matching, remaining));
    }
    let [
        Operation::Select {
            out: selected,
            selector: SelectorKind::ObjectsInSetOtherThanObject,
            inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        remaining @ ..,
    ] = remaining
    else {
        return Err(invalid_selector());
    };
    if inputs.as_slice() != [*matching, *source] {
        return Err(invalid_selector());
    }
    Ok((expansion, *selected, remaining))
}

fn expansion_name(expansion: ExpansionCode) -> Result<&'static str, RulesTextErrorKind> {
    expansion
        .oracle_name()
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            SemanticTokenKind::Expansion,
        ))
}

const fn invalid_selector() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("typed original-expansion permanent selection")
}
