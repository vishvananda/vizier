//! Contracts for typed actions that may suspend for a public or private decision.

use super::{
    ActionContract, ActionKind, ActionSuspension, ActionVisibility, Capability, ProgramKind,
    ValueType,
};

pub(super) const fn contract(kind: ActionKind) -> ActionContract {
    match kind {
        ActionKind::MayRemoveSourceCountersGainLife => source_counter_life(),
        ActionKind::MayMoveObject => may_move_object(),
        ActionKind::PayOrTakeDamageForDestroyedObjects => {
            destroy_objects_then_damage_controllers_unless_paid()
        }
        ActionKind::DestructionPayment => destruction_payment(),
        ActionKind::ChooseAndDestroyOneObject => choose_and_destroy_one_object(),
        ActionKind::MayAttachObject => may_attach_object(),
        ActionKind::GraveyardAttachmentChoice => may_return_source_attached_to_object(),
        ActionKind::MayCastCreatureCardFaceDown => may_cast_creature_card_face_down(),
        ActionKind::MadnessChoice | ActionKind::MiracleChoice | ActionKind::ReboundChoice => {
            optional_exiled_cast()
        }
        ActionKind::EqualizeLandHandCreatureCounts => equalize_land_hand_creature_counts(),
        ActionKind::LibraryTopChoiceAfterDraw => draw_then_put_chosen_on_library(),
        ActionKind::ThisTurnDrawnCardsLifeSettlement => draw_choose_cards_pay_life_or_top(),
        ActionKind::TargetHandDiscardByChooser => choose_cards_from_player_hand_to_discard(),
        ActionKind::TargetHandOptionalNonlandDiscardByChooser => {
            choose_optional_nonland_from_player_hand_to_discard()
        }
        ActionKind::LoseLifeDiscardAndSacrificeFraction => {
            lose_life_discard_and_sacrifice_fraction()
        }
        ActionKind::ForceLandManaAbilitiesAndTransferPool => {
            force_land_mana_abilities_and_transfer_pool()
        }
        ActionKind::PartitionDefendersAndRestrictBlocks => {
            partition_defenders_and_restrict_blocks()
        }
        ActionKind::ControlPlayerToPlayChosenHandCard => control_player_to_play_chosen_hand_card(),
        ActionKind::AnyPlayerMaySacrificePermanentsOrTakeDamage => any_player_sacrifice_or_damage(),
        _ => unreachable!(),
    }
}

const fn optional_exiled_cast() -> ActionContract {
    ActionContract {
        inputs: &[],
        required_capabilities: &[Capability::PlayerDecision, Capability::ZoneMoveProposal],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn any_player_sacrifice_or_damage() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Object,
            ValueType::ObjectSet,
            ValueType::Int,
            ValueType::Int,
        ],
        required_capabilities: &[Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

pub(super) const fn batch_optional_sacrifice_or_damage() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Object,
            ValueType::ObjectSet,
            ValueType::Int,
            ValueType::Int,
            ValueType::Bool,
            ValueType::Bool,
        ],
        ..any_player_sacrifice_or_damage()
    }
}

const fn may_move_object() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Player,
            ValueType::Target,
            ValueType::Region,
            ValueType::Player,
        ],
        required_capabilities: &[Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

/// Destroys the object set and, for each permanent destroyed, lets its
/// controller pay the generic amount instead of taking the damage: the
/// objects, whether they may regenerate, the damage and the payment.
const fn destroy_objects_then_damage_controllers_unless_paid() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::ObjectSet,
            ValueType::Bool,
            ValueType::Int,
            ValueType::Int,
        ],
        required_capabilities: &[Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 2,
    }
}

const fn destruction_payment() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::ObjectSet,
            ValueType::Bool,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
        ],
        required_capabilities: &[Capability::CostPayment, Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 3,
        per_item_work: 2,
    }
}

const fn source_counter_life() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Player,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
        ],
        required_capabilities: &[Capability::CandidateSelection, Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::ControllerPrivate,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn choose_and_destroy_one_object() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Player,
            ValueType::ObjectSet,
            ValueType::Bool,
            ValueType::Bool,
        ],
        required_capabilities: &[Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn may_attach_object() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Object, ValueType::ObjectSet],
        required_capabilities: &[Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn may_return_source_attached_to_object() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Player,
            ValueType::Object,
            ValueType::ObjectSet,
            ValueType::Bool,
        ],
        required_capabilities: &[
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
        ],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn may_cast_creature_card_face_down() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player],
        required_capabilities: &[Capability::CandidateSelection, Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::ControllerPrivate,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn equalize_land_hand_creature_counts() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::PlayerSet],
        required_capabilities: &[
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::StateQuery,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::ControllerPrivate,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 3,
        per_item_work: 3,
    }
}

/// CR 121.1 then 701.20: the player draws, then chooses that many cards from
/// their hand and puts them on top of their library in the chosen order.
const fn draw_then_put_chosen_on_library() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Int, ValueType::Int],
        required_capabilities: &[
            Capability::DrawProposal,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::ControllerPrivate,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 3,
        per_item_work: 2,
    }
}

const fn draw_choose_cards_pay_life_or_top() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Player,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
        ],
        required_capabilities: &[
            Capability::CandidateSelection,
            Capability::DrawProposal,
            Capability::LifeChangeProposal,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
        ],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::ControllerPrivate,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 4,
        per_item_work: 3,
    }
}

/// CR 701.9a with a chooser who is not the discarding player: the chooser
/// looks at that player's hand and picks the cards that player discards.
const fn choose_cards_from_player_hand_to_discard() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Player, ValueType::Int],
        required_capabilities: &[
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::DiscardProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::ControllerPrivate,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 3,
        per_item_work: 2,
    }
}

/// The controller privately looks at a target player's hand and may choose
/// one nonland card for that player to discard.
const fn choose_optional_nonland_from_player_hand_to_discard() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Player, ValueType::Int],
        required_capabilities: &[
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::DiscardProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::ControllerPrivate,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 3,
        per_item_work: 2,
    }
}

/// Each listed player loses a rounded-up fraction of their life, then discards
/// that fraction of their hand, then sacrifices that fraction of the creatures
/// and then of the lands they control, choosing each set (CR 118.3, 701.9a,
/// 701.21a). Each simultaneous step completes before the next step begins.
const fn lose_life_discard_and_sacrifice_fraction() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::PlayerSet, ValueType::Int],
        required_capabilities: &[
            Capability::CandidateSelection,
            Capability::DiscardProposal,
            Capability::LifeChangeProposal,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::ZoneMoveProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::ControllerPrivate,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 3,
        per_item_work: 3,
    }
}

pub(super) const fn each_player_resource_sequence() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::PlayerSet,
            ValueType::Int,
            ValueType::Int,
            ValueType::Player,
        ],
        required_capabilities: &[
            Capability::CandidateSelection,
            Capability::DamageProposal,
            Capability::DiscardProposal,
            Capability::LifeChangeProposal,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::TapStateProposal,
            Capability::ZoneMoveProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::ControllerPrivate,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 3,
        per_item_work: 3,
    }
}

const fn force_land_mana_abilities_and_transfer_pool() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target],
        required_capabilities: &[Capability::CandidateSelection, Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::RulesAuthority,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 3,
        per_item_work: 2,
    }
}

const fn partition_defenders_and_restrict_blocks() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player],
        required_capabilities: &[Capability::CandidateSelection, Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 3,
        per_item_work: 2,
    }
}

const fn control_player_to_play_chosen_hand_card() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player],
        required_capabilities: &[Capability::CandidateSelection, Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::ControllerPrivate,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 3,
        per_item_work: 2,
    }
}
