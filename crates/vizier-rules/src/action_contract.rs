//! Game-owned action contracts used by the shared verifier.
use std::collections::BTreeMap;

use crate::{
    ActionContractIr, ActionKind, ActionSuspension, CapabilityIr, ProgramIr, ProgramKind, Register,
    ValueType,
};

/// A linked game's typed action vocabulary. Tags are scoped to the selected
/// game artifact schema; execution must honor the declared work and suspension.
pub trait ProgramAction: Copy + std::fmt::Debug + Eq + Ord + std::hash::Hash + 'static {
    /// Program format supported by this game's action vocabulary.
    const IR_VERSION: u16;

    fn contract(self) -> ActionContractIr<Self>;
    fn tag(self) -> u16;
    /// Whether a later owner reads this action only among the top-level
    /// operations. The shared verifier refuses it in a block.
    fn requires_top_level(self) -> bool {
        false
    }
    /// Whether the action goes back to the start of its program.
    fn repeats_program(self) -> bool {
        false
    }
    /// Whether homogeneous calls of this action may batch inside `Simultaneous`.
    fn batches_simultaneously(self) -> bool {
        false
    }
    /// Optional operands form one complete tail after the required inputs.
    /// Partial tails and all other arities are refused by the shared verifier.
    fn optional_inputs(self) -> &'static [ValueType] {
        &[]
    }
    /// Whether an invocation can state the first optional inputs and leave out
    /// the ones after them. Without this, the optional tail is complete.
    fn optional_tail_may_stop(self) -> bool {
        false
    }
    /// Operands that can follow the required inputs in any number, each of
    /// one of these types. The action reads their count from its required
    /// inputs and refuses a count that does not agree.
    fn variadic_inputs(self) -> &'static [ValueType] {
        &[]
    }
    /// Whether the operands agree with each other, where their types alone do
    /// not say it. `constants` holds the integer constants of the program.
    fn operands_agree(self, _inputs: &[Register], _constants: &BTreeMap<u16, i64>) -> bool {
        true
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
    fn requires_top_level(self) -> bool {
        self.is_resolving_spell_exit() || self == Self::DiscoverWithResult
    }
    fn repeats_program(self) -> bool {
        matches!(self, Self::RepeatProcess | Self::RepeatProcessCapped)
    }
    fn batches_simultaneously(self) -> bool {
        self == Self::LoseGame
    }
    fn optional_tail_may_stop(self) -> bool {
        matches!(
            self,
            Self::CopyStackObject
                | Self::CopyTargetSpell
                | Self::CopyStackObjectForEach
                | Self::OfferPlays
                | Self::CreateReplacementEffect
                | Self::ManifestCards
        )
    }
    fn optional_inputs(self) -> &'static [ValueType] {
        match self {
            // The face-down profile of the cards, and whether they enter
            // tapped. Without them the cards are manifested. Then whether
            // each card enters under the control of its owner.
            Self::ManifestCards => &[ValueType::Int, ValueType::Bool, ValueType::Bool],
            // The object or player that the card enters attached to.
            Self::ReturnCardTransformed => &[ValueType::Target],
            // TurnFaceDown defaults to the ordinary 2/2 profile. For a token of
            // a chosen subtype: the X in its base power and toughness.
            Self::TurnFaceDown
            | Self::CreateTokensByChosenSubtype
            | Self::ManageLinkedExileSet
            | Self::AddResource
            | Self::ProduceColoredMana
            | Self::CombatTargetPaymentChoice
            | Self::DiscardHand => &[ValueType::Int],
            // The player whose draw is replaced, and the target that the
            // body names.
            Self::CreateReplacementEffect => &[ValueType::Player, ValueType::Target],
            // The greatest mana value of an offered spell and its subtype.
            Self::OfferPlays => &[ValueType::Int, ValueType::Subtype],
            Self::RelocateObject => &[ValueType::Object, ValueType::ObjectSet, ValueType::Player],
            Self::ShuffleLibrary | Self::Amass => &[ValueType::ObjectSet],
            // The opponent of a clash that no one chooses.
            Self::Clash | Self::MoveHandsToLibraries => &[ValueType::Player],
            Self::ReorderRegionTop => &[ValueType::Region],
            // Whether the copies may take new targets (rule 707.10c). Absent,
            // they may. Then the player who controls the copies (rule
            // 707.10). Absent, the controller of the effect. Then the
            // exceptions of the copy (rule 707.9), and whether they apply to
            // a copy of a permanent spell alone. Absent, they always apply.
            Self::CopyStackObject => &[
                ValueType::Bool,
                ValueType::Player,
                ValueType::Definition,
                ValueType::Bool,
            ],
            Self::CopyStackObjectForEach => &[ValueType::ObjectSet, ValueType::Definition],
            // The player who controls the copy of the target spell, and the
            // exceptions of that copy.
            Self::CopyTargetSpell => &[ValueType::Player, ValueType::Definition],
            // The object whose copy the tokens are. The one new target that
            // the effect names (rule 115.7b).
            Self::CreateTokensWithEntryCounters | Self::RetargetStackObject => &[ValueType::Object],
            // The second subtype of a reveal offer.
            Self::ElectEntryCost => &[ValueType::Subtype],
            // For a relocation: the object enters tapped (rule 614.1c). For a
            // selection: the count is required.
            Self::CounteredObjectRelocation
            | Self::ObjectSelection
            | Self::ChooseInspectedLibraryTopPlacement
            | Self::ReorderLibraryObjects => &[ValueType::Bool],
            Self::ObjectSetZoneChange => &[ValueType::Ability],
            // The Army that the program chose (rule 701.47a). Without it the
            // resolution object choice or the only Army names it.
            Self::BecomeCopy => &[ValueType::Definition],
            Self::ExileTopForPlay => &[ValueType::Duration],
            // For an attacking entry: the counter kind and the number that the
            // creature enters with.
            Self::CreatePreventionShield | Self::PutAttackingWithChoice => {
                &[ValueType::Int, ValueType::Int]
            }
            Self::CreateObjectCombatDamagePrevention => &[
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
            _ => &[],
        }
    }

    fn variadic_inputs(self) -> &'static [ValueType] {
        match self {
            // The source, the recipient and the redirection recipient, and
            // the value that a described source keeps, which can be the one
            // object that the description excepts.
            Self::CreateDamageEffect => &[
                ValueType::Target,
                ValueType::Object,
                ValueType::ObjectSet,
                ValueType::Int,
                ValueType::Color,
                ValueType::Player,
            ],
            // The flags and the counters that the entry adds to the copy.
            Self::ChooseEntryCopy => &[ValueType::Int],
            // The required count, then a test of the whole answer: its code,
            // a number bound and the groups.
            Self::ObjectSelection => &[ValueType::Bool, ValueType::Int, ValueType::ObjectSet],
            // The descriptions that the objects of one answer stand for, or
            // a test of each answer: its code, a number bound and its groups.
            // For a conditional entry: the objects and the number that it reads.
            Self::PlayersObjectSelection | Self::ConditionalEntry => {
                &[ValueType::ObjectSet, ValueType::Int]
            }
            // The call of each coin, true for heads.
            Self::FlipCalledCoins => &[ValueType::Bool],
            // The required count, the order and the library owner, then a
            // test of the whole answer: its code, a number bound and the
            // groups.
            Self::BindLibrarySelection => &[
                ValueType::Bool,
                ValueType::Player,
                ValueType::Int,
                ValueType::ObjectSet,
            ],
            _ => &[],
        }
    }

    fn operands_agree(self, inputs: &[Register], constants: &BTreeMap<u16, i64>) -> bool {
        if self == Self::ManageLinkedExileSet && inputs.len() == 2 {
            constants
                .get(&inputs[1].index)
                .and_then(|value| crate::LinkedExileSetFollowup::from_operand(*value))
                .is_some()
        } else if self == Self::BindLibrarySelection {
            crate::library_selection_operands::agree(inputs, constants)
        } else if self == Self::TurnFaceDown {
            match inputs {
                [_] => true,
                [_, profile] => constants
                    .get(&profile.index)
                    .copied()
                    .and_then(crate::FaceDownCreature::from_tag)
                    .is_some(),
                _ => false,
            }
        } else if self == Self::ObjectSetZoneChange {
            let mode = crate::ObjectSetZoneChangeMode::AtBothEndsOfOwnersLibraries;
            let split = inputs.get(1).and_then(|input| constants.get(&input.index))
                == Some(&i64::from(mode.tag()));
            split
                == inputs
                    .get(2)
                    .is_some_and(|input| input.value_type == ValueType::ObjectSet)
        } else if self == Self::PlayersObjectSelection {
            crate::players_selection_contract::agree(inputs, constants)
        } else if self == Self::ScheduleProgram && inputs.len() == 3 {
            // Index zero is implicit. The only other link is the second payload.
            constants.get(&inputs[2].index) == Some(&1)
        } else if self == Self::CreateDelayedTriggeredAbility && inputs.len() == 4 {
            // Without an index the creation arms the first payload with every
            // value that the program captured. With one it takes only the value
            // that was captured for it.
            matches!(constants.get(&inputs[3].index), Some(0 | 1))
        } else {
            true
        }
    }
    fn alternate_inputs(self, kind: ProgramKind) -> &'static [ValueType] {
        match self {
            // An offer with a greatest mana value and an object that a spell
            // must share a card type with, in place of a subtype.
            Self::OfferPlays
                if matches!(
                    kind,
                    ProgramKind::Resolution | ProgramKind::TriggerResolution
                ) =>
            {
                &[
                    ValueType::Player,
                    ValueType::ObjectSet,
                    ValueType::Int,
                    ValueType::Int,
                    ValueType::Int,
                    ValueType::Int,
                    ValueType::Object,
                ]
            }
            // Two disjoint ordered sets entering libraries simultaneously.
            Self::ObjectSetZoneChange
                if matches!(
                    kind,
                    ProgramKind::Resolution | ProgramKind::TriggerResolution
                ) =>
            {
                &[ValueType::ObjectSet, ValueType::Int, ValueType::ObjectSet]
            }
            // A search of several zones: chooser, the cards of the zones that
            // need no question, count, whether one of them must be found,
            // order, owner, the library cards and whether to search them.
            Self::BindLibrarySelection
                if matches!(
                    kind,
                    ProgramKind::Resolution | ProgramKind::TriggerResolution
                ) =>
            {
                &[
                    ValueType::Player,
                    ValueType::ObjectSet,
                    ValueType::Int,
                    ValueType::Bool,
                    ValueType::Bool,
                    ValueType::Player,
                    ValueType::ObjectSet,
                    ValueType::Bool,
                ]
            }
            Self::SetObjectTapped
                if matches!(
                    kind,
                    ProgramKind::Resolution | ProgramKind::TriggerResolution
                ) =>
            {
                &[ValueType::ObjectSet, ValueType::Bool]
            }
            // A set that enters the battlefield together, each with the
            // counters: objects, owners' control, tapped, kind, amount.
            Self::CounteredObjectRelocation
                if matches!(
                    kind,
                    ProgramKind::Resolution | ProgramKind::TriggerResolution
                ) =>
            {
                &[
                    ValueType::ObjectSet,
                    ValueType::Bool,
                    ValueType::Bool,
                    ValueType::Int,
                    ValueType::Int,
                ]
            }
            // A second, separately registered, capture-free step payload.
            Self::ScheduleProgram if kind == ProgramKind::Resolution => &[
                ValueType::Ability,
                ValueType::ScheduleBoundary,
                ValueType::Int,
            ],
            // A fourth operand is the index of the payload of the ability.
            Self::CreateDelayedTriggeredAbility
                if matches!(
                    kind,
                    ProgramKind::Resolution | ProgramKind::TriggerResolution
                ) =>
            {
                &[
                    ValueType::Ability,
                    ValueType::Target,
                    ValueType::Duration,
                    ValueType::Int,
                ]
            }
            Self::ElectEntryCost if matches!(kind, ProgramKind::Replacement) => &[ValueType::Int],
            // Chance draws the objects in place of the player: the last
            // operand, after the required count.
            Self::ObjectSelection => &[
                ValueType::Player,
                ValueType::ObjectSet,
                ValueType::Int,
                ValueType::Bool,
                ValueType::Bool,
            ],
            Self::InspectLibraryTop | Self::InspectHand => {
                &[ValueType::Player, ValueType::Player, ValueType::ObjectSet]
            }
            // The dealers are permanents that the instruction reads, not an
            // announced group.
            Self::ApplySourcePowerDamageToTarget
                if matches!(
                    kind,
                    ProgramKind::Resolution | ProgramKind::TriggerResolution
                ) =>
            {
                &[ValueType::ObjectSet, ValueType::Target]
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
        if self == Self::DiscoverWithResult {
            let ActionSuspension::TypedContinuationWithCaptures(outputs) =
                self.contract().suspension
            else {
                return None;
            };
            if !outputs.iter().all(|spec| program.captures.contains(spec)) {
                return None;
            }
        }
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
