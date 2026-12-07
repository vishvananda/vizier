//! Programs for an end-step return from death history and its control-loss payload.

use crate::{
    AbilityDefId, AbilityKind, AbilityLinkRole, DefinitionCatalog, TriggerEventKind, TriggerSubject,
};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, ObjectSetZoneChangeMode, Operation, Program,
    ProgramKind, Register, SelectorKind, ValueType,
};

const ABILITY: Register = Register::new(0, ValueType::Ability);
const SOURCE: Register = Register::new(1, ValueType::Object);

#[must_use]
pub fn return_program() -> Program {
    let arrivals = Register::new(2, ValueType::ObjectSet);
    let mode = Register::new(3, ValueType::Int);
    let action = ActionKind::ObjectSetZoneChange;
    program(
        vec![ABILITY, SOURCE],
        [
            Capability::CandidateSelection,
            Capability::DiscardProposal,
            Capability::DrawProposal,
            Capability::RevealProposal,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(action),
        ],
        vec![
            Operation::Select {
                out: arrivals,
                selector: SelectorKind::DeathArrivalsOfCreaturesDamagedBySource,
                inputs: vec![SOURCE],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: mode,
                value: i64::from(ObjectSetZoneChangeMode::BattlefieldArrivalsWithControlLoss.tag()),
            },
            apply(action, vec![arrivals, mode, ABILITY]),
            Operation::Return,
        ],
    )
}

#[must_use]
pub fn is_return_program(program: &Program) -> bool {
    program.parameters == [ABILITY, SOURCE] && *program == return_program()
}

#[must_use]
pub fn sacrifice_program() -> Program {
    let arrivals = Register::new(0, ValueType::ObjectSet);
    let controller = Register::new(1, ValueType::Player);
    let sacrifices = Register::new(2, ValueType::ObjectSet);
    let action = ActionKind::BatchSacrifice;
    program(
        vec![arrivals, controller],
        [
            Capability::CandidateSelection,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(action),
        ],
        vec![
            Operation::Select {
                out: sacrifices,
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: vec![arrivals, controller],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            apply(action, vec![sacrifices]),
            Operation::Return,
        ],
    )
}

/// The exact linked delayed ability armed by this return program.
#[must_use]
pub fn linked_sacrifice(catalog: &DefinitionCatalog, source: AbilityDefId) -> Option<AbilityDefId> {
    let source = catalog.ability(source)?;
    let link = source.link?;
    if link.role != AbilityLinkRole::LinkedReference
        || !is_return_program(catalog.program(source.programs.resolution?)?)
    {
        return None;
    }
    let companion = catalog.ability(catalog.linked_ability_pair(source.id)?)?;
    let paired = companion.link?;
    let trigger = companion.trigger.as_ref()?;
    (companion.owner == source.owner
        && companion.kind == AbilityKind::Triggered
        && paired.role == AbilityLinkRole::Pair
        && paired.group == link.group
        && trigger.event == TriggerEventKind::ControllerChanged
        && trigger.subject == TriggerSubject::Source
        && trigger.additional_events.is_empty()
        && trigger.captures.is_empty()
        && catalog.program(companion.programs.resolution?)? == &sacrifice_program())
        .then_some(companion.id)
}

fn program<const N: usize>(
    parameters: Vec<Register>,
    capabilities: [Capability; N],
    operations: Vec<Operation>,
) -> Program {
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from(capabilities),
        operations,
    }
}

fn apply(kind: ActionKind, inputs: Vec<Register>) -> Operation {
    Operation::ApplyAction {
        kind,
        inputs,
        continuation_slot: None,
        item_bound: MAXIMUM_BOUNDED_ITEMS,
    }
}
