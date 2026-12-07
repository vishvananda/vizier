use vizier_rules::{
    ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, Program, RegionKind, SelectorKind,
};

use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, PermanentType,
    TriggerEventKind, TriggerSubject,
};

use super::fragments::{TokenBuilder, source_subject};
use super::misc_render::resolution_program;
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

const INVALID: RulesTextErrorKind =
    RulesTextErrorKind::InvalidProgramShape("uncalled object coin batch");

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
    let (subtypes, regeneration) =
        operands(resolution_program(catalog, ability)?).ok_or(INVALID)?;
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" enters, flip a coin for each creature");
    if !subtypes.is_empty() {
        output.text(" that isn't a ");
    }
    for (index, name) in subtypes.iter().enumerate() {
        let id = catalog.registries.subtypes.id_for(name).ok_or(INVALID)?;
        if index > 0 {
            output.text(match (index == subtypes.len() - 1, subtypes.len()) {
                (true, 2) => " or ",
                (true, _) => ", or ",
                (false, _) => ", ",
            });
        }
        output.token(RulesTextToken::Subtype(id, TermCase::Canonical));
    }
    output.text(". Destroy each creature whose coin comes up tails.");
    if !regeneration {
        output.text(" They can't be regenerated.");
    }
    Ok(output.finish())
}

fn operands(program: &Program) -> Option<(Vec<&str>, bool)> {
    let [
        Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt {
            out: mask,
            value: type_mask,
        },
        Operation::Select {
            out,
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs: base,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        filters @ ..,
        Operation::ConstBool {
            out: regeneration,
            value: allowed,
        },
        Operation::ApplyAction {
            kind: ActionKind::SampleUncalledCoinsPerObject,
            inputs,
            continuation_slot: None,
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if *type_mask != i64::from(PermanentType::Creature.runtime_bit())
        || base.as_slice() != [*region, *mask]
    {
        return None;
    }
    let mut objects = *out;
    let mut subtypes = Vec::new();
    for filter in filters.chunks(2) {
        let [
            Operation::ConstSubtype { out, value },
            Operation::Select {
                out: next,
                selector: SelectorKind::ObjectsInSetWithoutSubtype,
                inputs,
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
        ] = filter
        else {
            return None;
        };
        if inputs.as_slice() != [objects, *out] {
            return None;
        }
        objects = *next;
        subtypes.push(value.as_str());
    }
    (inputs.as_slice() == [objects, *regeneration]).then_some((subtypes, *allowed))
}
