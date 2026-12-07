//! Resolution-time hand choice reuses the canonical tapped attacking movement.
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, IterationAuthority, Operation, Program,
    ProgramKind, ProposalKind, RegionKind, Register, SelectorKind, ValueType,
};

#[must_use]
pub fn program() -> Program {
    let chosen = Register::new(0, ValueType::ObjectSet);
    let defender = Register::new(1, ValueType::Player);
    let controller = Register::new(2, ValueType::Player);
    let battlefield = Register::new(3, ValueType::Region);
    let defender_target = Register::new(4, ValueType::Target);
    let object = Register::new(5, ValueType::Object);
    let target = Register::new(6, ValueType::Target);
    let viewers = Register::new(7, ValueType::PlayerSet);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![chosen, defender, controller],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::ControllerAtCreation,
            value_type: ValueType::Player,
        }],
        required_capabilities: [
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::RevealProposal,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::PutTappedAttacking),
        ]
        .into(),
        operations: vec![
            Operation::Select {
                out: viewers,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: vec![],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Reveal,
                inputs: vec![chosen, viewers],
            },
            Operation::Capture {
                capture_tag: 0,
                value: controller,
            },
            Operation::ResolveRegion {
                out: battlefield,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::AsTarget {
                out: defender_target,
                input: defender,
            },
            Operation::ForEach {
                collection: chosen,
                item: object,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::AsTarget {
                        out: target,
                        input: object,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::PutTappedAttacking,
                        inputs: vec![target, battlefield, controller, defender_target, defender],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
            },
            Operation::Return,
        ],
    }
}

/// The existing resolution-object choice supplies this program's one optional
/// hand card; the ordinary instruction cursor owns its movement afterward.
#[must_use]
pub fn supports(ability: &crate::AbilityDefinition, candidate: &Program) -> bool {
    let Some(choice) = ability.resolution_object_choice.as_ref() else {
        return false;
    };
    ability.kind == crate::AbilityKind::Triggered
        && ability.targets.is_empty()
        && ability.resolution_payment.is_none()
        && ability.resolution_sacrifice.is_none()
        && choice.minimum == 0
        && choice.maximum == 1
        && choice.reveal
        && choice.source_player == crate::TriggerPlayer::AbilityController
        && choice.chooser == crate::TriggerPlayer::AbilityController
        && matches!(&choice.predicate, crate::TargetPredicate::ZoneCards {
            zone: crate::AbilityZone::Hand, card_types, required_supertypes, ..
        } if card_types.len() == 1 && required_supertypes.is_empty())
        && *candidate == program()
}
