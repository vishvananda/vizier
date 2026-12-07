//! Return the exact captured exile occurrence if it is still there.

use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind, Register,
    ValueType,
};

#[must_use]
pub fn program() -> Program {
    let subject = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let exile = Register::new(2, ValueType::Region);
    let in_exile = Register::new(3, ValueType::Bool);
    let target = Register::new(4, ValueType::Target);
    let owner = Register::new(5, ValueType::Player);
    let hand = Register::new(6, ValueType::Region);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject, controller],
        captures: Vec::new(),
        required_capabilities: [
            Capability::StateQuery,
            Capability::RegionQuery,
            Capability::OwnerQuery,
            Capability::ZoneMoveProposal,
        ]
        .into(),
        operations: vec![
            Operation::ResolveRegion {
                out: exile,
                kind: RegionKind::Exile,
                owner: None,
            },
            Operation::Query {
                out: in_exile,
                kind: QueryKind::ObjectInRegion,
                inputs: vec![subject, exile],
            },
            Operation::If {
                condition: in_exile,
                then_operations: vec![
                    Operation::AsTarget {
                        out: target,
                        input: subject,
                    },
                    Operation::Query {
                        out: owner,
                        kind: QueryKind::Owner,
                        inputs: vec![target],
                    },
                    Operation::ResolveRegion {
                        out: hand,
                        kind: RegionKind::Hand,
                        owner: Some(owner),
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::ZoneMove,
                        inputs: vec![target, hand, controller],
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn is_payload(catalog: &crate::DefinitionCatalog, ability: &crate::AbilityDefinition) -> bool {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        == Some(&program())
        && catalog
            .linked_ability_with_role(ability.id, crate::AbilityLinkRole::LinkedReference)
            .and_then(|id| catalog.ability(id))
            .and_then(|source| source.programs.resolution)
            .is_some_and(|source| crate::scheduled_face_down_return(catalog, source, ability.id))
}
