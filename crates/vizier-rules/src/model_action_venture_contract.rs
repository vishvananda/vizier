//! Venture suspends for public dungeon or room selection.
use super::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind, ValueType};

pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player],
        required_capabilities: &[
            crate::Capability::CandidateSelection,
            crate::Capability::PlayerDecision,
            crate::Capability::ChoiceRecordProposal,
            crate::Capability::ZoneMoveProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        ActionKind, Capability, NativeRegistry, Operation, Program, ProgramKind, Register,
        ValueType, VerificationErrorKind, verify,
    };

    pub(crate) fn venture_requires_public_player_selection_and_a_typed_continuation() {
        let cast = crate::RevealedDrawDisposition::MayCastWithoutManaCost;
        let discard = crate::RevealedDrawDisposition::DiscardUnlessCardTypes(4);
        assert_eq!(
            crate::RevealedDrawDisposition::from_operand(cast.operand()),
            Some(cast)
        );
        assert_eq!(
            crate::RevealedDrawDisposition::from_operand(discard.operand()),
            Some(discard)
        );
        for invalid in [-2, 0, 256] {
            assert!(crate::RevealedDrawDisposition::from_operand(invalid).is_none());
        }
        assert_eq!(ActionKind::RevealedDraw.tag(), 185);
        assert_eq!(
            ActionKind::RevealedDraw.contract().inputs,
            &[ValueType::Player, ValueType::Int, ValueType::Int]
        );
        assert_eq!(ActionKind::ExileTopForPlay.tag(), 264);
        assert_eq!(
            crate::ProgramAction::optional_inputs(ActionKind::ExileTopForPlay),
            &[ValueType::Duration]
        );
        let action = ActionKind::VentureIntoDungeon;
        assert_eq!(action.tag(), 182);
        assert_eq!(ActionKind::from_tag(182), Some(action));
        let player = Register::new(0, ValueType::Player);
        let mut capabilities: std::collections::BTreeSet<_> = action
            .contract()
            .required_capabilities
            .iter()
            .copied()
            .collect();
        capabilities.insert(Capability::CoreAction(action));
        let mut program = Program {
            version: crate::IR_VERSION,
            continuation_version: crate::CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![player],
            captures: Vec::new(),
            required_capabilities: capabilities,
            operations: vec![
                Operation::ApplyAction {
                    kind: action,
                    inputs: vec![player],
                    continuation_slot: Some(0),
                    item_bound: crate::MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Return,
            ],
        };
        let registry = NativeRegistry::default();
        assert!(verify(&program, &registry).is_ok());
        program.kind = ProgramKind::TriggerResolution;
        assert!(verify(&program, &registry).is_ok());
        program.kind = ProgramKind::ContinuousContribution;
        assert_eq!(
            verify(&program, &registry).unwrap_err().kind,
            VerificationErrorKind::ActionProgramKindMismatch
        );
        program.kind = ProgramKind::Resolution;
        let Operation::ApplyAction {
            continuation_slot, ..
        } = &mut program.operations[0]
        else {
            unreachable!();
        };
        *continuation_slot = None;
        assert_eq!(
            verify(&program, &registry).unwrap_err().kind,
            VerificationErrorKind::ActionContinuationMismatch
        );
    }
}

pub(in crate::model) mod monstrosity_action_contract {
    //! The fixed counter-change contract for monstrosity.
    use crate::model::{
        ActionContract, ActionSuspension, ActionVisibility, ProgramKind, ValueType,
    };

    pub(in crate::model) const fn contract() -> ActionContract {
        ActionContract {
            inputs: &[ValueType::Target, ValueType::Int],
            required_capabilities: &[crate::Capability::CounterChangeProposal],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 2,
            per_item_work: 1,
        }
    }
}

pub(crate) mod resources {
    //! The resources printed by discard and sacrifice resolution instructions.
    tagged_kinds! {
        tag = u8;
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum ResourcePaymentKind {
            DiscardCard = 1,
            SacrificeArtifact = 2,
            SacrificeCreature = 3,
            SacrificeLand = 4,
            SacrificeArtifactCreatureOrLand = 5,
            SacrificeArtifactCreatureAndLand = 6,
        }
    }

    impl ResourcePaymentKind {
        #[must_use]
        pub const fn allows_terms(self, life_loss: i64, optional: bool) -> bool {
            life_loss >= 0
                && (!matches!(self, Self::SacrificeArtifactCreatureAndLand)
                    || (life_loss == 0 && !optional))
        }

        #[must_use]
        pub const fn maximum_objects(self) -> u16 {
            match self {
                Self::SacrificeArtifactCreatureAndLand => 3,
                Self::DiscardCard
                | Self::SacrificeArtifact
                | Self::SacrificeCreature
                | Self::SacrificeLand
                | Self::SacrificeArtifactCreatureOrLand => 1,
            }
        }
    }

    use crate::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind, ValueType};
    pub(crate) const fn contract() -> ActionContract {
        ActionContract {
            inputs: &[
                ValueType::Player,
                ValueType::Int,
                ValueType::Int,
                ValueType::Bool,
            ],
            required_capabilities: &[
                crate::Capability::CandidateSelection,
                crate::Capability::PlayerDecision,
                crate::Capability::ZoneMoveProposal,
                crate::Capability::LifeChangeProposal,
            ],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::TypedContinuation,
            base_work: 1,
            per_item_work: 1,
        }
    }
}
