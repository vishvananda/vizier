//! Game-owned action contracts used by the shared verifier.
use crate::{
    ActionContractIr, ActionKind, ActionSuspension, CapabilityIr, ProgramIr, ProgramKind, ValueType,
};

/// A linked game's typed action vocabulary. Tags are scoped to the selected
/// game artifact schema; execution must honor the declared work and suspension.
pub trait ProgramAction: Copy + std::fmt::Debug + Eq + Ord + std::hash::Hash + 'static {
    /// Program format supported by this game's action vocabulary.
    const IR_VERSION: u16;

    fn contract(self) -> ActionContractIr<Self>;
    fn tag(self) -> u16;
    /// Optional operands form one complete tail after the required inputs.
    /// Partial tails and all other arities are refused by the shared verifier.
    fn optional_inputs(self) -> &'static [ValueType] {
        &[]
    }
    /// A complete alternative to the required operands in this program kind.
    fn alternate_inputs(self, _kind: ProgramKind) -> &'static [ValueType] {
        &[]
    }
    /// An action with a typed optional tail can use it to select a mode with
    /// different suspension behavior. The operand types are verified first.
    fn invocation_suspension(self, _input_count: usize) -> ActionSuspension {
        self.contract().suspension
    }

    /// Validate game-owned invocation context and return its required
    /// capabilities. The default uses the unconditional action contract.
    fn invocation_capabilities<Q, C>(
        self,
        _input_count: usize,
        _program: &ProgramIr<Q, Self, C>,
    ) -> Option<&'static [CapabilityIr<Self>]> {
        Some(self.contract().required_capabilities)
    }
}

impl ProgramAction for ActionKind {
    const IR_VERSION: u16 = crate::IR_VERSION;

    fn contract(self) -> ActionContractIr<Self> {
        self.contract()
    }
    fn tag(self) -> u16 {
        self.tag()
    }
    fn optional_inputs(self) -> &'static [ValueType] {
        match self {
            Self::AddResource
            | Self::ProduceColoredMana
            | Self::CombatTargetPaymentChoice
            | Self::DiscardHand => &[ValueType::Int],
            Self::RelocateObject => &[ValueType::Object, ValueType::ObjectSet, ValueType::Player],
            Self::ShuffleLibrary => &[ValueType::ObjectSet],
            Self::BindLibrarySelection => &[ValueType::Bool, ValueType::Bool, ValueType::Player],
            Self::ReorderRegionTop => &[ValueType::Region],
            Self::ObjectSelection
            | Self::ChooseInspectedLibraryTopPlacement
            | Self::ReorderLibraryObjects => &[ValueType::Bool],
            Self::ObjectSetZoneChange => &[ValueType::Ability],
            Self::MoveHandsToLibraries => &[ValueType::Player],
            Self::ExileTopForPlay => &[ValueType::Duration],
            Self::CreatePreventionShield => &[ValueType::Int, ValueType::Int],
            Self::CreateObjectCombatDamagePrevention => &[
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
            _ => &[],
        }
    }

    fn alternate_inputs(self, kind: ProgramKind) -> &'static [ValueType] {
        match self {
            Self::SetObjectTapped
                if matches!(
                    kind,
                    ProgramKind::Resolution | ProgramKind::TriggerResolution
                ) =>
            {
                &[ValueType::ObjectSet, ValueType::Bool]
            }
            Self::InspectLibraryTop => {
                &[ValueType::Player, ValueType::Player, ValueType::ObjectSet]
            }
            Self::InspectedLibraryCardToHand => {
                &[ValueType::Player, ValueType::Int, ValueType::Region]
            }
            _ => &[],
        }
    }

    fn invocation_capabilities<Q, C>(
        self,
        input_count: usize,
        program: &ProgramIr<Q, ActionKind, C>,
    ) -> Option<&'static [CapabilityIr<Self>]> {
        if self == Self::DiscardHand && input_count == 2 {
            crate::hand_restock_program::discard_restock_bonus(program)?;
            return Some(&[CapabilityIr::DrawProposal]);
        }
        Some(self.contract().required_capabilities)
    }

    fn invocation_suspension(self, input_count: usize) -> ActionSuspension {
        if self == Self::ExileTopForPlay && input_count == 3 {
            return ActionSuspension::Never;
        }
        self.contract().suspension
    }
}
