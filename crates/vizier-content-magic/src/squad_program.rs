//! Canonical executable contract for squad's captured source/count entry trigger.
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, Register, ValueType,
};
#[must_use]
pub fn program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let definition = Register::new(1, ValueType::Definition);
    let player = Register::new(2, ValueType::Player);
    let count = Register::new(3, ValueType::Int);
    let parameters = vec![source, definition, player, count];
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: parameters.clone(),
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([Capability::CreateTokenProposal]),
        operations: vec![
            Operation::ProposeEvent {
                kind: ProposalKind::CreateTokenCopy,
                inputs: parameters,
            },
            Operation::Return,
        ],
    }
}
#[must_use]
pub fn valid(ability: &crate::AbilityDefinition, catalog: &crate::DefinitionCatalog) -> bool {
    ability.trigger.as_ref().is_some_and(|trigger| {
        let cost_valid = match trigger.captures.as_slice() {
            [crate::TriggerCapture::SquadPayments(crate::SquadCost::Mana(cost))] => {
                catalog.cost(*cost).is_some()
            }
            [crate::TriggerCapture::SquadPayments(crate::SquadCost::ExileGraveyard(count))] => {
                *count > 0
            }
            _ => false,
        };
        cost_valid
            && trigger.event == crate::TriggerEventKind::ZoneChange
            && trigger.subject == crate::TriggerSubject::Source
            && trigger.to_zone == Some(crate::AbilityZone::Battlefield)
            && trigger.from_zone.is_none()
            && trigger.additional_events.is_empty()
            && trigger.intervening_condition.is_none()
            && ability.targets.is_empty()
            && ability.token_definitions.len() == 1
            && ability
                .programs
                .resolution
                .and_then(|id| catalog.program(id))
                .is_some_and(|p| *p == program())
    })
}
