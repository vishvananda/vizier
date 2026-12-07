use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, ObjectRelationKind, Operation, Program,
    ProgramKind, SelectorKind, ValueType,
};

use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let activation = ability
        .activation
        .as_ref()
        .filter(|activation| {
            activation.source_disposition == crate::ActivationSourceDisposition::Sacrifice
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "sacrifice-this-Aura activated ability",
        ))?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached blocker destruction program",
        ))?;
    if !is_destroy_nonwall_blockers_program(program) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached non-Wall blocker destruction action",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Destroy all non-");
    let wall = catalog.registries.subtypes.id_for("Wall").ok_or(
        RulesTextErrorKind::MissingSemanticToken(crate::rules_text::SemanticTokenKind::Subtype),
    )?;
    output.token(RulesTextToken::Subtype(wall, TermCase::Canonical));
    output.text(" creatures blocking enchanted creature.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn is_destroy_nonwall_blockers_program(program: &Program) -> bool {
    if program.kind != ProgramKind::Resolution
        || program.parameters.len() != 1
        || program.parameters[0].value_type != ValueType::Object
        || !program.captures.is_empty()
        || !program
            .required_capabilities
            .contains(&Capability::CandidateSelection)
        || !program
            .required_capabilities
            .contains(&Capability::CoreAction(ActionKind::DestroyObjects))
    {
        return false;
    }
    let [
        Operation::ConstInt {
            out: attachment,
            value: 3,
        },
        Operation::Select {
            out: attached,
            selector: SelectorKind::RelatedObjectsOfObject,
            inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ForEach {
            collection,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: vizier_rules::IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    if inputs.as_slice() != [program.parameters[0], *attachment] || collection != attached {
        return false;
    }
    is_destroy_blockers(operations, *item)
}

fn is_destroy_blockers(operations: &[Operation], source: vizier_rules::Register) -> bool {
    let [
        Operation::ConstInt {
            out: relation,
            value: relation_kind,
        },
        Operation::Select {
            out: blockers,
            selector: SelectorKind::RelatedObjectsOfObject,
            inputs: related_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstInt {
            out: creature_type,
            value,
        },
        Operation::Select {
            out: creatures,
            selector: SelectorKind::ObjectsInSetByCardType,
            inputs: creature_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstSubtype {
            out: wall,
            value: wall_name,
        },
        Operation::Select {
            out: non_walls,
            selector: SelectorKind::ObjectsInSetWithoutSubtype,
            inputs: non_wall_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstBool {
            out: regeneration_allowed,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObjects,
            inputs: destroy_inputs,
            continuation_slot: None,
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = operations
    else {
        return false;
    };
    ObjectRelationKind::from_runtime_tag(*relation_kind)
        == Some(ObjectRelationKind::CurrentBlockers)
        && related_inputs.as_slice() == [source, *relation]
        && *value == i64::from(crate::PermanentType::Creature.runtime_bit())
        && creature_inputs.as_slice() == [*blockers, *creature_type]
        && wall_name == "Wall"
        && non_wall_inputs.as_slice() == [*creatures, *wall]
        && destroy_inputs.as_slice() == [*non_walls, *regeneration_allowed]
}
