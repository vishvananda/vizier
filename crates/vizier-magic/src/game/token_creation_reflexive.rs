//! Successful attached creation observes the creating spell's reflexive ability.
//! Failed attachment creates no object, so it cannot produce this observation.
use super::{EngineFault, query::RulesQuery, triggers::ObservedTrigger};
use crate::state::{CardSubstrate, ObjectReference, ObjectRole, TypedValue};
use vizier_content_magic::decode_attached_creation_reflexive as ordinal;
use vizier_content_magic::{AbilityDefinition, DefinitionCatalog};
use vizier_core::{EventSeq, ObjectId};

pub(super) fn valid_capture(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    matches!(values, [TypedValue::Object(_)])
        && catalog.abilities.iter().any(|parent| {
            parent.owner == ability.owner
                && parent
                    .programs
                    .resolution
                    .and_then(|id| catalog.program(id))
                    .and_then(ordinal)
                    == Some(ability.ordinal)
        })
}

pub(super) fn collect(
    query: RulesQuery<'_>,
    created: ObjectId,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let Some(object) = query.object(created) else {
        return Ok(());
    };
    let Some(CardSubstrate::Token {
        definition,
        created_by: source,
        ..
    }) = object
        .representation
        .card_like()
        .map(|card| &card.substrate)
    else {
        return Ok(());
    };
    if query.active_flow().stack.resolving.as_ref() != Some(source) {
        return Ok(());
    }
    let ObjectReference::Live(source_id) = source else {
        return Ok(());
    };
    let Some(ObjectRole::Spell(spell)) = query.object(*source_id).map(|object| &object.role) else {
        return Ok(());
    };
    let Some(parent) = query.spell_ability(*source_id) else {
        return Ok(());
    };
    let Some(ordinal) = parent
        .programs
        .resolution
        .and_then(|id| query.pack.catalog().program(id))
        .and_then(ordinal)
    else {
        return Ok(());
    };
    if parent.token_definitions.as_slice() != [*definition] {
        return Err(EngineFault::AbilityDefinition);
    }
    let mut targets = spell.choices.targets();
    let Some(crate::state::TargetRef::Object(subject)) = targets.next() else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    if targets.next().is_some() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let ability = query
        .pack
        .catalog()
        .ability_on_owner(parent.owner, ordinal)
        .and_then(|id| query.pack.catalog().ability(id))
        .ok_or(EngineFault::AbilityDefinition)?;
    output.push(ObservedTrigger {
        address: query.address(),
        ability: ability.clone(),
        source: source.clone(),
        controller: spell.controller,
        caused_by,
        captured: vec![TypedValue::Object(ObjectReference::Live(*subject))],
    });
    Ok(())
}
