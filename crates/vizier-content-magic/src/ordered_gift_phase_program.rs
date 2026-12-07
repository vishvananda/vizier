//! Typed ordered spell program for a token batch, a promised controller rule
//! group, and movement of the resolving source. Not an admission policy.
use vizier_rules::{
    ActionKind, Capability, CapturedRuleKind, DurationKind, DurationPlayer, MAXIMUM_BOUNDED_ITEMS,
    Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind, Register, ValueType,
};

/// An extra-turn gift, an unconditional token batch, a conditional phase-out
/// and captured player restrictions, and finally exile of the resolving spell.
#[must_use]
pub fn program(count: i64) -> Option<Program> {
    if !(1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(&count) {
        return None;
    }
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let definition = Register::new(2, ValueType::Definition);
    let promised = Register::new(3, ValueType::Bool);
    let gifted = Register::new(4, ValueType::Player);
    let token_count = Register::new(5, ValueType::Int);
    let subject = Register::new(6, ValueType::Target);
    let duration = Register::new(7, ValueType::Duration);
    let life = Register::new(8, ValueType::CapturedRule);
    let protection = Register::new(9, ValueType::CapturedRule);
    let source_target = Register::new(10, ValueType::Target);
    let exile = Register::new(11, ValueType::Region);
    let gift_count = Register::new(12, ValueType::Int);
    let rule = |value, out| Operation::ConstCapturedRule { out, value };
    let create = |captured| Operation::ApplyAction {
        kind: ActionKind::CreateRuleEffect,
        inputs: vec![captured, subject, duration],
        continuation_slot: None,
        item_bound: 1,
    };
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, controller, definition],
        captures: Vec::new(),
        required_capabilities: [
            Capability::StateQuery,
            Capability::CreateTokenProposal,
            Capability::ZoneMoveProposal,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::GrantExtraTurn),
            Capability::CoreAction(ActionKind::PhaseOutControlledPermanents),
            Capability::CoreAction(ActionKind::CreateRuleEffect),
        ]
        .into(),
        operations: vec![
            Operation::Query {
                out: promised,
                kind: QueryKind::GiftWasPromised,
                inputs: Vec::new(),
            },
            Operation::If {
                condition: promised,
                then_operations: vec![
                    Operation::Query {
                        out: gifted,
                        kind: QueryKind::GiftRecipient,
                        inputs: Vec::new(),
                    },
                    Operation::ConstInt {
                        out: gift_count,
                        value: 1,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::GrantExtraTurn,
                        inputs: vec![gifted],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::ConstInt {
                out: token_count,
                value: count,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs: vec![definition, controller, token_count],
            },
            Operation::If {
                condition: promised,
                then_operations: vec![
                    Operation::ApplyAction {
                        kind: ActionKind::PhaseOutControlledPermanents,
                        inputs: vec![controller],
                        continuation_slot: None,
                        item_bound: MAXIMUM_BOUNDED_ITEMS,
                    },
                    Operation::AsTarget {
                        out: subject,
                        input: controller,
                    },
                    Operation::ConstDuration {
                        out: duration,
                        value: DurationKind::UntilNextTurn {
                            player: DurationPlayer::EffectController,
                        },
                    },
                    rule(CapturedRuleKind::PlayerLifeTotalLocked, life),
                    create(life),
                    rule(CapturedRuleKind::PlayerProtectionFromEverything, protection),
                    create(protection),
                ],
                else_operations: Vec::new(),
            },
            Operation::AsTarget {
                out: source_target,
                input: source,
            },
            Operation::ResolveRegion {
                out: exile,
                kind: RegionKind::Exile,
                owner: None,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![source_target, exile, controller],
            },
            Operation::Return,
        ],
    })
}

/// Only canonical, complete typed programs are decoded; partial or reordered
/// effects cannot masquerade as this sequence.
#[must_use]
pub fn token_count(candidate: &Program) -> Option<i64> {
    let Operation::ConstInt { value, .. } = candidate.operations.get(2)? else {
        return None;
    };
    (program(*value).as_ref() == Some(candidate)).then_some(*value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_ordered_gift_program_rejects_mutations() {
        let original = program(4).unwrap();
        assert_eq!(token_count(&original), Some(4));
        assert!(program(0).is_none());
        assert!(program(i64::from(MAXIMUM_BOUNDED_ITEMS) + 1).is_none());
        let mut wrong = original.clone();
        wrong.operations.swap(3, 4);
        assert_eq!(token_count(&wrong), None);
        let mut wrong = original.clone();
        let Operation::If {
            then_operations, ..
        } = &mut wrong.operations[4]
        else {
            panic!("promised branch")
        };
        then_operations.remove(4);
        assert_eq!(token_count(&wrong), None);
        let mut wrong = original;
        let Operation::If {
            else_operations, ..
        } = &mut wrong.operations[1]
        else {
            panic!("gift branch")
        };
        else_operations.push(Operation::Return);
        assert_eq!(token_count(&wrong), None);
    }
}
