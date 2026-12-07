//! Render the checked until-loss series with its typed counter payoff.

use vizier_rules::{ActionKind, Operation, ProposalKind, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, CounterKind, DefinitionCatalog,
    TriggerEventKind, TriggerSubject,
};

use super::fragments::{TokenBuilder, counter_indefinite_article, source_subject};
use super::misc_render::resolution_program;
use super::token::{RulesTextErrorKind, RulesTextToken};

const INVALID: RulesTextErrorKind =
    RulesTextErrorKind::InvalidProgramShape("called until-loss coin series");

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or(INVALID)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || !ability.targets.is_empty()
    {
        return Err(INVALID);
    }
    let producer = resolution_program(catalog, ability)?;
    let [source_ability] = producer.parameters.as_slice() else {
        return Err(INVALID);
    };
    if source_ability.value_type != ValueType::Ability
        || !matches!(
            producer.operations.as_slice(),
            [Operation::ApplyAction {
                kind: ActionKind::StartCalledCoinSeries,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            }, Operation::Return] if inputs.as_slice() == [*source_ability]
        )
    {
        return Err(INVALID);
    }
    let linked = catalog
        .linked_ability_pair(ability.id)
        .and_then(|id| catalog.ability(id))
        .ok_or(INVALID)?;
    let payoff = resolution_program(catalog, linked)?;
    let [wins, source] = payoff.parameters.as_slice() else {
        return Err(INVALID);
    };
    let [
        Operation::ConstInt { out: kind, value },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
        Operation::Return,
    ] = payoff.operations.as_slice()
    else {
        return Err(INVALID);
    };
    if (wins.value_type, source.value_type) != (ValueType::Int, ValueType::Target)
        || inputs.as_slice() != [*source, *kind, *wins]
    {
        return Err(INVALID);
    }
    let counter = CounterKind::from_runtime_tag(*value).ok_or(INVALID)?;
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" enters, flip a coin until you lose a flip. Put ");
    output.text(counter_indefinite_article(counter));
    output.token(RulesTextToken::Counter(counter));
    output.text(" on ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" for each flip you won.");
    Ok(output.finish())
}
