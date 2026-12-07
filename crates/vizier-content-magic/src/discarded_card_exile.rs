//! Move one observed discard from its discarder's graveyard.

use crate::{
    AbilityDefinition, AbilityZone, DefinitionCatalog, TriggerControllerScope, TriggerEventKind,
    TriggerSubject, ZoneChangeReasonFilter,
};
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind, Register,
    ValueType,
};

#[must_use]
pub fn program() -> Program {
    let discarded = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let graveyard = Register::new(2, ValueType::Region);
    let in_graveyard = Register::new(3, ValueType::Bool);
    let target = Register::new(4, ValueType::Target);
    let exile = Register::new(5, ValueType::Region);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![discarded, controller],
        captures: Vec::new(),
        required_capabilities: [
            Capability::StateQuery,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
        ]
        .into(),
        operations: vec![
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(controller),
            },
            Operation::Query {
                out: in_graveyard,
                kind: QueryKind::ObjectInRegion,
                inputs: vec![discarded, graveyard],
            },
            Operation::If {
                condition: in_graveyard,
                then_operations: vec![
                    Operation::AsTarget {
                        out: target,
                        input: discarded,
                    },
                    Operation::ResolveRegion {
                        out: exile,
                        kind: RegionKind::Exile,
                        owner: None,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::ZoneMove,
                        inputs: vec![target, exile, controller],
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn is_ability(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == TriggerEventKind::ZoneChange
            && trigger.from_zone == Some(AbilityZone::Hand)
            && trigger.to_zone.is_none()
            && trigger.zone_change_reason == ZoneChangeReasonFilter::Discard
            && trigger.controller_scope == TriggerControllerScope::SourceController
            && trigger.subject == TriggerSubject::Any
            && trigger.additional_events.is_empty()
            && trigger.captures.is_empty()
    }) && ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        == Some(&program())
}
