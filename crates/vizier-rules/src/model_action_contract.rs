//! The typed contract each core action publishes: its inputs, required
//! capabilities, program kinds, visibility, suspension and work price.

use super::{
    ActionContract, ActionContractParts, ActionKind, ActionSuspension, ActionVisibility,
    Capability, CaptureKind, CaptureSpec, ProgramKind, ValueType,
};

const DRAW_AND_DISCARD_INPUTS: &[ValueType] = &[
    ValueType::Player,
    ValueType::Int,
    ValueType::Int,
    ValueType::Bool,
];

pub(super) const fn simple_action_contract(kind: ActionKind) -> ActionContract {
    const RESOLUTION: &[ProgramKind] = &[ProgramKind::Resolution, ProgramKind::TriggerResolution];
    const RESOURCE: &[ProgramKind] = &[
        ProgramKind::Resolution,
        ProgramKind::ActivatedCost,
        ProgramKind::TriggerResolution,
    ];
    if matches!(
        kind,
        ActionKind::RevealedDraw | ActionKind::DrawRevealDiscardUnlessCardTypes
    ) {
        return revealed_draw_contract(kind);
    }
    if matches!(
        kind,
        ActionKind::RandomHandProcedure
            | ActionKind::ManageLinkedExile
            | ActionKind::ManageLinkedExileSet
            | ActionKind::ManageMonarchExile
            | ActionKind::RepeatCoinFlipDamage
    ) {
        return resolution_action_contract(kind);
    }
    if matches!(kind, ActionKind::DealSacrificedPowerDamageAndExile) {
        return sacrificed_power_damage_contract();
    }
    if matches!(
        kind,
        ActionKind::InspectHand | ActionKind::InspectLibraryTop | ActionKind::InspectObject
    ) {
        return inspection_contract(kind);
    }
    let (inputs, required_capabilities, allowed_program_kinds, visibility, suspension):
        ActionContractParts = match kind {
        ActionKind::AddResource => (
            &[ValueType::Player, ValueType::Int, ValueType::Int],
            &[],
            RESOURCE,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::AddValidatedResource => (
            &[
                ValueType::Player,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
            &[],
            RESOURCE,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::DiscardRandom => (
            &[ValueType::Player, ValueType::Int],
            &[],
            RESOLUTION,
            ActionVisibility::ControllerPrivate,
            ActionSuspension::Never,
        ),
        ActionKind::DiscardChosen => (
            &[ValueType::Player, ValueType::Player],
            &[Capability::CandidateSelection, Capability::PlayerDecision],
            RESOLUTION,
            ActionVisibility::ControllerPrivate,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::DrawThenDiscardChosen => (
            DRAW_AND_DISCARD_INPUTS,
            &[Capability::DrawProposal, Capability::CandidateSelection, Capability::PlayerDecision],
            RESOLUTION,
            ActionVisibility::ControllerPrivate,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::CounterStackObject
        | ActionKind::RegenerateObject
        | ActionKind::SacrificeObject
        | ActionKind::CoinFlipTargetSacrifice => (
            &[ValueType::Target],
            &[],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps => (
            &[ValueType::Target, ValueType::Bool],
            &[Capability::ZoneMoveProposal],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::ConsultLibraryForNamedCard => (
            &[ValueType::Player, ValueType::CardName, ValueType::Int],
            &[Capability::ZoneMoveProposal, Capability::RevealProposal],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::ReturnTargetAndOwnedAurasToOwnersHands => (
            &[ValueType::Target, ValueType::Player, ValueType::Int],
            &[Capability::ZoneMoveProposal],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::DestroyObject | ActionKind::PhaseOutUntilSourceLeaves => (
            &[ValueType::Target, ValueType::Bool],
            &[],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::ChangeCombatMembership => (
            &[ValueType::CombatMembership, ValueType::ObjectSet],
            &[],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::DestroyObjects => (
            &[ValueType::ObjectSet, ValueType::Bool],
            &[],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::ScheduleProgram => schedule_contract(&[ValueType::Ability, ValueType::ScheduleBoundary]),
        ActionKind::ProgramForObjectControllerSchedule => schedule_contract(&[
            ValueType::Ability,
            ValueType::ScheduleBoundary,
            ValueType::Object,
        ]),
        ActionKind::ScheduleCancellableProgram => (
            &[
                ValueType::Ability,
                ValueType::ScheduleBoundary,
                ValueType::Player,
                ValueType::Int,
            ],
            &[],
            RESOLUTION,
            ActionVisibility::RulesAuthority,
            ActionSuspension::Never,
        ),
        ActionKind::CreateDelayedTriggeredAbility => (
            &[ValueType::Ability, ValueType::Target, ValueType::Duration],
            &[],
            RESOLUTION,
            ActionVisibility::RulesAuthority,
            ActionSuspension::Never,
        ),
        ActionKind::ResolveRandomBinaryOutcome => (
            &[ValueType::Ability, ValueType::Bool],
            &[],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::ResolveCoinFlipLifeStakes => (
            &[ValueType::Target],
            &[],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::ColorChoice => (
            &[ValueType::Player],
            &[Capability::PlayerDecision],
            &[ProgramKind::TriggerResolution],
            ActionVisibility::ControllerPrivate,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::MayDrawCards => (
            &[ValueType::Player, ValueType::Int],
            &[Capability::PlayerDecision],
            &[ProgramKind::TriggerResolution],
            ActionVisibility::ControllerPrivate,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::ReduceSpeed => (
            &[ValueType::Player, ValueType::Int, ValueType::Int],
            &[],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::RememberPlayer => (
            &[ValueType::Player],
            &[],
            &[ProgramKind::TriggerResolution],
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::GrantExtraTurn
        | ActionKind::GrantExtraTurnAfterNext
        | ActionKind::IncreaseSpeed | ActionKind::LoseGame => (
            &[ValueType::Player],
            &[],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::ControlPlayerNextTurn | ActionKind::ControlPlayerNextCombat => (
            &[ValueType::Player, ValueType::Player],
            &[],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::GrantExtraTurns => (
            &[ValueType::Player, ValueType::Int],
            &[],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::RepeatProcess | ActionKind::ProcessStart => (
            &[],
            &[],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::RepeatProcessCapped => (
            &[ValueType::Int],
            &[],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        _ => unreachable!(),
    };
    ActionContract {
        inputs,
        required_capabilities,
        allowed_program_kinds,
        visibility,
        suspension,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn revealed_draw_contract(kind: ActionKind) -> ActionContract {
    let (inputs, capabilities): (&'static [ValueType], &'static [Capability]) =
        if matches!(kind, ActionKind::RevealedDraw) {
            (
                &[ValueType::Player, ValueType::Int, ValueType::Int],
                &[
                    Capability::DrawProposal,
                    Capability::RevealProposal,
                    Capability::CandidateSelection,
                    Capability::PlayerDecision,
                ],
            )
        } else {
            (
                &[ValueType::Player, ValueType::Int],
                &[Capability::DrawProposal],
            )
        };
    ActionContract {
        inputs,
        required_capabilities: capabilities,
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn schedule_contract(inputs: &'static [ValueType]) -> ActionContractParts {
    (
        inputs,
        &[],
        &[
            ProgramKind::Resolution,
            ProgramKind::ActivatedCost,
            ProgramKind::TriggerResolution,
        ],
        ActionVisibility::RulesAuthority,
        ActionSuspension::Never,
    )
}

const fn sacrificed_power_damage_contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::ObjectSet, ValueType::Object],
        required_capabilities: &[Capability::DamageProposal, Capability::ZoneMoveProposal],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

pub(super) const fn object_set_zone_change_contract(_kind: ActionKind) -> ActionContract {
    ActionContract {
        inputs: &[ValueType::ObjectSet, ValueType::Int],
        required_capabilities: &[
            Capability::DiscardProposal,
            Capability::DrawProposal,
            Capability::RevealProposal,
            Capability::ZoneMoveProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn inspection_contract(kind: ActionKind) -> ActionContract {
    let (inputs, required_capabilities): (&[ValueType], &[Capability]) = match kind {
        ActionKind::InspectHand => (
            &[ValueType::Player, ValueType::Player, ValueType::Bool],
            &[],
        ),
        ActionKind::InspectLibraryTop => (
            &[ValueType::Player, ValueType::Player, ValueType::Int],
            &[Capability::RegionQuery],
        ),
        ActionKind::InspectObject => (
            &[ValueType::Player, ValueType::Target],
            &[Capability::TargetValidation],
        ),
        _ => unreachable!(),
    };
    ActionContract {
        inputs,
        required_capabilities,
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::ControllerPrivate,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn resolution_action_contract(kind: ActionKind) -> ActionContract {
    const RESOLUTION: &[ProgramKind] = &[ProgramKind::Resolution, ProgramKind::TriggerResolution];
    let (inputs, required_capabilities, allowed_program_kinds, visibility, suspension):
        ActionContractParts = match kind {
        ActionKind::RandomHandProcedure => (
            &[ValueType::Player, ValueType::Int],
            &[
                Capability::CandidateSelection,
                Capability::DiscardProposal,
                Capability::LifeChangeProposal,
                Capability::PlayerDecision,
                Capability::RevealProposal,
            ],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::ManageLinkedExile => (
            &[ValueType::Target, ValueType::Int],
            &[Capability::ZoneMoveProposal],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::ManageLinkedExileSet | ActionKind::ManageMonarchExile => (
            &[ValueType::ObjectSet],
            &[Capability::ZoneMoveProposal],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::RepeatCoinFlipDamage => (
            &[ValueType::Player, ValueType::Target],
            &[],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        _ => unreachable!(),
    };
    ActionContract {
        inputs,
        required_capabilities,
        allowed_program_kinds,
        visibility,
        suspension,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn ordered_zone_special_contract(kind: ActionKind) -> ActionContract {
    const RESOLUTION: &[ProgramKind] = &[ProgramKind::Resolution];
    let (inputs, required_capabilities, allowed_program_kinds, visibility, suspension):
        ActionContractParts = match kind {
        ActionKind::OrderRegionCardsIntoRegion => (
            &[
                ValueType::Player,
                ValueType::Region,
                ValueType::Region,
                ValueType::Int,
            ],
            &[
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::RegionQuery,
            ],
            RESOLUTION,
            ActionVisibility::ControllerPrivate,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::RepeatedRegionCardChoiceWithOptionalManaPayment => (
            &[
                ValueType::Player,
                ValueType::Player,
                ValueType::Region,
                ValueType::Region,
                ValueType::Int,
                ValueType::Int,
            ],
            &[
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::RegionQuery,
                Capability::CostPayment,
            ],
            RESOLUTION,
            ActionVisibility::ControllerPrivate,
            ActionSuspension::TypedContinuation,
        ),
        _ => unreachable!(),
    };
    ActionContract {
        inputs,
        required_capabilities,
        allowed_program_kinds,
        visibility,
        suspension,
        base_work: 2,
        per_item_work: 1,
    }
}

pub(super) const fn optional_player_int_contract(kind: ActionKind) -> ActionContract {
    let (base_work, per_item_work) = match kind {
        ActionKind::MayDrawCards => (2, 1),
        ActionKind::OptionalLifeGain => (1, 1),
        _ => unreachable!(),
    };
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Int],
        required_capabilities: &[Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::ControllerPrivate,
        suspension: ActionSuspension::TypedContinuation,
        base_work,
        per_item_work,
    }
}

pub(super) const fn bind_reanimated_aura_contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Ability, ValueType::Player, ValueType::Bool],
        required_capabilities: &[Capability::StateQuery, Capability::ZoneMoveProposal],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

pub(super) const fn tapped_contract(kind: ActionKind) -> ActionContract {
    let (inputs, allowed_program_kinds): (&[_], &[_]) = match kind {
        ActionKind::SetObjectTapped => (
            &[ValueType::Target, ValueType::Bool],
            &[
                ProgramKind::Resolution,
                ProgramKind::TriggerResolution,
                ProgramKind::Replacement,
            ],
        ),
        ActionKind::SetObjectTappedIfDamageDealtToTarget => (
            &[
                ValueType::Object,
                ValueType::DamageResult,
                ValueType::Target,
                ValueType::Bool,
            ],
            &[ProgramKind::TriggerResolution],
        ),
        _ => unreachable!(),
    };
    ActionContract {
        inputs,
        required_capabilities: &[],
        allowed_program_kinds,
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

pub(super) const fn object_owner_contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Player],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

pub(super) const fn ordered_zone_contract(kind: ActionKind) -> ActionContract {
    const RESOLUTION: &[ProgramKind] = &[ProgramKind::Resolution];
    const RESOLUTION_OR_TRIGGER: &[ProgramKind] =
        &[ProgramKind::Resolution, ProgramKind::TriggerResolution];
    let (inputs, required_capabilities, allowed_program_kinds, visibility, suspension):
        ActionContractParts = match kind {
        ActionKind::SearchRegion => (
            &[
                ValueType::Player,
                ValueType::Player,
                ValueType::Region,
                ValueType::Region,
                ValueType::Int,
            ],
            &[Capability::CandidateSelection, Capability::PlayerDecision],
            RESOLUTION_OR_TRIGGER,
            ActionVisibility::ControllerPrivate,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::OfferPlays => (
            &[
                ValueType::Player,
                ValueType::ObjectSet,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
            &[Capability::CandidateSelection, Capability::PlayerDecision],
            RESOLUTION_OR_TRIGGER,
            ActionVisibility::ControllerPrivate,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::ExileTopForPlay => (
            &[ValueType::Player, ValueType::Int],
            &[
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::ZoneMoveProposal,
            ],
            RESOLUTION_OR_TRIGGER,
            ActionVisibility::Public,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::RandomlyExileTopCards => (
            &[
                ValueType::Player,
                ValueType::Region,
                ValueType::Region,
                ValueType::Int,
                ValueType::Int,
            ],
            &[],
            RESOLUTION,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::ReorderLibraryObjects => (
            &[ValueType::Player, ValueType::ObjectSet, ValueType::Bool],
            &[],
            RESOLUTION_OR_TRIGGER,
            ActionVisibility::ControllerPrivate,
            ActionSuspension::Never,
        ),
        ActionKind::ShuffleGraveyard => (
            &[ValueType::Player],
            &[Capability::RegionQuery],
            RESOLUTION_OR_TRIGGER,
            ActionVisibility::Public,
            ActionSuspension::Never,
        ),
        ActionKind::ShuffleLibrary => (
            &[ValueType::Player],
            &[],
            RESOLUTION_OR_TRIGGER,
            ActionVisibility::ControllerPrivate,
            ActionSuspension::Never,
        ),
        ActionKind::ReorderRegionTop => (
            &[ValueType::Player, ValueType::Region, ValueType::Int],
            &[
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::RegionQuery,
            ],
            RESOLUTION_OR_TRIGGER,
            ActionVisibility::ControllerPrivate,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::InspectedLibraryCardToHand => (
            &[ValueType::Player, ValueType::Int, ValueType::Bool],
            &[
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::RegionQuery,
                Capability::RevealProposal,
                Capability::ZoneMoveProposal,
            ],
            RESOLUTION_OR_TRIGGER,
            ActionVisibility::ControllerPrivate,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::ChooseInspectedLibraryTopPlacement => (
            &[ValueType::Player, ValueType::Int, ValueType::Bool],
            &[
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::RegionQuery,
                Capability::ZoneMoveProposal,
            ],
            RESOLUTION_OR_TRIGGER,
            ActionVisibility::ControllerPrivate,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::MoveTargetsToRegionInChosenOrder => (
            &[ValueType::Player, ValueType::TargetSet, ValueType::Region],
            &[Capability::CandidateSelection, Capability::PlayerDecision],
            RESOLUTION,
            ActionVisibility::ControllerPrivate,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::MayShuffleLibrary => (
            &[ValueType::Player, ValueType::Player],
            &[Capability::PlayerDecision],
            RESOLUTION,
            ActionVisibility::ControllerPrivate,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::MayDrawCards => (
            &[ValueType::Player, ValueType::Int],
            &[Capability::PlayerDecision],
            &[ProgramKind::TriggerResolution],
            ActionVisibility::ControllerPrivate,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::OrderRegionCardsIntoRegion
        | ActionKind::RepeatedRegionCardChoiceWithOptionalManaPayment => {
            return ordered_zone_special_contract(kind);
        }
        _ => unreachable!(),
    };
    ActionContract {
        inputs,
        required_capabilities,
        allowed_program_kinds,
        visibility,
        suspension,
        base_work: 2,
        per_item_work: 1,
    }
}

pub(super) const fn discard_hand_contract(kind: ActionKind) -> ActionContract {
    let inputs = match kind {
        ActionKind::DiscardHands => &[ValueType::PlayerSet] as &[_],
        ActionKind::DiscardHand => &[ValueType::Player],
        _ => unreachable!(),
    };
    ActionContract {
        inputs,
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

pub(super) const fn captured_rule_contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::CapturedRule,
            ValueType::Target,
            ValueType::Duration,
        ],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::RulesAuthority,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

pub(super) const fn life_paid_mana_permission_contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Player,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
            ValueType::Duration,
        ],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

pub(super) const fn combat_assignment_contract(kind: ActionKind) -> ActionContract {
    let (required_capabilities, suspension) = match kind {
        ActionKind::ReassignCombatBlocks => (
            &[Capability::CandidateSelection, Capability::PlayerDecision] as &[_],
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::ForceTargetBlocksAllAttackers => (&[] as &[_], ActionSuspension::Never),
        _ => unreachable!(),
    };
    ActionContract {
        inputs: if matches!(kind, ActionKind::ReassignCombatBlocks) {
            &[ValueType::TargetSet, ValueType::Bool]
        } else {
            &[ValueType::Target]
        },
        required_capabilities,
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension,
        base_work: 2,
        per_item_work: 1,
    }
}

/// Retired: `RetargetStackObject` does this. The number stays because the
/// stable base ruleset names it.
pub(super) const fn reassign_spell_target_contract() -> ActionContract {
    let mut contract = retarget_stack_object_contract();
    contract.inputs = &[ValueType::Target];
    contract
}

/// CR 115.7: new targets for a spell or ability on the stack.
pub(super) const fn retarget_stack_object_contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Object, ValueType::Player, ValueType::Int],
        required_capabilities: &[Capability::CandidateSelection, Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

/// Each selected creature's controller may pay before resolution continues
/// (CR 118.12, 509.1h). The generic amounts allow a full and partial payment.
/// The optional color instead adds one colored mana to a single payment.
/// The first-strike policy uses a locked target capture for its effect.
pub(super) const fn combat_target_payment_contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Ability,
            ValueType::TargetSet,
            ValueType::Int,
            ValueType::Int,
            ValueType::Bool,
        ],
        required_capabilities: &[
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::StateQuery,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuationWithCaptures(&[CaptureSpec {
            tag: 0,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        }]),
        base_work: 2,
        per_item_work: 1,
    }
}

/// CR 701.3: attaching one already targeted permanent to another.
pub(super) const fn attach_target_contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Target],
        required_capabilities: &[Capability::TargetValidation],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

/// Attaches the resolving ability's source permanent to its chosen target.
pub(super) const fn attach_source_contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target],
        required_capabilities: &[Capability::TargetValidation],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

/// Attaches each member of a set to one object or player.
pub(super) const fn attach_objects_contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::ObjectSet, ValueType::Target],
        required_capabilities: &[Capability::TargetValidation],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

/// Unattaches each member of a set.
pub(super) const fn unattach_objects_contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::ObjectSet],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

pub(super) const fn target_player_mana_contract(kind: ActionKind) -> ActionContract {
    let inputs: &'static [ValueType] = match kind {
        ActionKind::TapLandsControlledByTargetPlayer => &[ValueType::Target, ValueType::Bool],
        ActionKind::EmptyTargetPlayerManaPool => &[ValueType::Target],
        _ => unreachable!(),
    };
    ActionContract {
        inputs,
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

pub(super) const fn counter_payment_contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Target,
            ValueType::Int,
            ValueType::Bool,
            ValueType::Bool,
        ],
        required_capabilities: &[
            Capability::CostCalculation,
            Capability::CostPayment,
            Capability::PlayerDecision,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

/// Damage that a prevention or redirection effect may not intercept while its
/// recipient is a creature. Noncreature recipients keep the ordinary pipeline.
pub(super) const fn unpreventable_creature_damage_contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Int],
        required_capabilities: &[Capability::DamageProposal],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

/// Damage dealt to each player in turn order unless that player pays either the
/// colored requirement or the generic alternative carried by the operands.
pub(super) const fn each_player_damage_payment_contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::PlayerSet,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
        ],
        required_capabilities: &[
            Capability::CostCalculation,
            Capability::CostPayment,
            Capability::DamageProposal,
            Capability::PlayerDecision,
        ],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

pub(super) const fn copy_decision_contract(kind: ActionKind) -> ActionContract {
    let (inputs, allowed_program_kinds): (&'static [ValueType], &'static [ProgramKind]) = match kind
    {
        ActionKind::ChooseEntryCopy => (
            &[ValueType::ObjectSet, ValueType::Bool, ValueType::Bool],
            &[ProgramKind::Replacement],
        ),
        ActionKind::CopyTargetSpell => (
            &[
                ValueType::Target,
                ValueType::Bool,
                ValueType::Int,
                ValueType::Bool,
            ],
            &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        ),
        ActionKind::MayBecomeCopyOfTarget => (
            &[ValueType::Target, ValueType::Bool, ValueType::Bool],
            &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        ),
        _ => unreachable!(),
    };
    ActionContract {
        inputs,
        required_capabilities: &[Capability::CandidateSelection, Capability::PlayerDecision],
        allowed_program_kinds,
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

pub(super) const fn object_integer_decision_contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Target,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
            ValueType::Bool,
        ],
        required_capabilities: &[Capability::CandidateSelection, Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

pub(super) const fn entry_integer_decision_contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Int, ValueType::Int, ValueType::Int],
        required_capabilities: &[Capability::CandidateSelection, Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Replacement],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

/// The number of counters to choose and the two or three kinds offered.
pub(super) const fn entry_counter_choice_contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
        ],
        required_capabilities: &[Capability::CandidateSelection, Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Replacement],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

/// The program's captured answer to its most recent entry offer.
pub const ENTRY_OFFER_CAPTURE: u16 = 65_519;

/// An offer of a cost, made as a permanent enters, asks its payer. The cost
/// is the operand: one or two subtypes of the card to reveal, or in a
/// replacement the alternate form, an amount of life.
pub(super) const fn entry_payment_contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Subtype],
        required_capabilities: &[Capability::CandidateSelection, Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Replacement],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuationWithCaptures(&[CaptureSpec {
            tag: ENTRY_OFFER_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Bool,
        }]),
        base_work: 2,
        per_item_work: 1,
    }
}

/// An offer to pay with objects, made as a permanent enters: the objects, the
/// act, the count with zero for any number, and whether a payer who does not
/// pay puts the card into the graveyard.
pub(super) const fn entry_objects_contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::ObjectSet,
            ValueType::Int,
            ValueType::Int,
            ValueType::Bool,
        ],
        ..entry_payment_contract()
    }
}

pub(super) const fn entry_decision_contract(kind: ActionKind) -> ActionContract {
    ActionContract {
        inputs: if matches!(kind, ActionKind::ChooseEntryValue) {
            &[ValueType::EntryValueDomain]
        } else {
            &[]
        },
        required_capabilities: &[Capability::CandidateSelection, Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Replacement],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

pub(super) const fn public_decision_contract(kind: ActionKind) -> ActionContract {
    const RESOLUTION: &[ProgramKind] = &[ProgramKind::Resolution, ProgramKind::TriggerResolution];
    let inputs: &'static [ValueType] = match kind {
        ActionKind::ChooseTextWordSubstitution => &[ValueType::Target, ValueType::Int],
        ActionKind::ChooseTappedState => &[ValueType::Target],
        _ => unreachable!(),
    };
    ActionContract {
        inputs,
        required_capabilities: &[Capability::PlayerDecision],
        allowed_program_kinds: RESOLUTION,
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

pub(super) const fn prevention_contract(kind: ActionKind) -> ActionContract {
    const RESOLUTION: &[ProgramKind] = &[ProgramKind::Resolution, ProgramKind::TriggerResolution];
    const DECISION: &[Capability] = &[Capability::CandidateSelection, Capability::PlayerDecision];
    let (inputs, required_capabilities, suspension): (
        &'static [ValueType],
        &'static [Capability],
        ActionSuspension,
    ) = match kind {
        ActionKind::CreatePreventionShield => (
            &[ValueType::Target, ValueType::Int],
            &[],
            ActionSuspension::Never,
        ),
        ActionKind::PreventionShieldWithCounterRider => (
            &[
                ValueType::Target,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Ability,
            ],
            &[],
            ActionSuspension::Never,
        ),
        ActionKind::CreateCombatDamagePrevention => (&[], &[], ActionSuspension::Never),
        ActionKind::CreateDamageEffect => (
            // Damage, change, change value, players, budget, next time only,
            // rider, duration, then the form of the source, of the
            // recipient and of the redirection recipient. The operands that
            // those forms name follow in that order.
            &[
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Bool,
                ValueType::Int,
                ValueType::Duration,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
            &[],
            ActionSuspension::Never,
        ),
        ActionKind::InstallAttackingCreaturesWithoutFlyingDamagePrevention => {
            (&[ValueType::Player], &[], ActionSuspension::Never)
        }
        ActionKind::InstallObjectDamagePrevention
        | ActionKind::CreateObjectCombatDamagePrevention
        | ActionKind::MayCreateObjectCombatDamagePrevention
        | ActionKind::RedirectAttachedDamageToTarget => {
            (&[ValueType::Target], &[], ActionSuspension::Never)
        }
        ActionKind::CreateDamageRedirectionToPlayer => (
            &[ValueType::Target, ValueType::Player, ValueType::Int],
            &[],
            ActionSuspension::Never,
        ),
        ActionKind::CreateChosenSourceDamagePrevention => (
            &[ValueType::Int, ValueType::Int, ValueType::Bool],
            DECISION,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::SpecialDamagePrevention | ActionKind::CreateUnblockedCombatDamagePrevention => {
            (
                &[ValueType::Int],
                DECISION,
                ActionSuspension::TypedContinuation,
            )
        }
        ActionKind::CreateChosenSourceDamageRedirection
        | ActionKind::ShieldObjectFromChosenSource
        | ActionKind::PreventChosenSourceDamageToTarget => (
            &[ValueType::Target],
            DECISION,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::ChooseDamageSource => (
            // The kind of the filter and its mask.
            &[ValueType::Int, ValueType::Int],
            DECISION,
            ActionSuspension::TypedContinuation,
        ),
        ActionKind::CreateChosenSourceDamageReflection => {
            (&[], DECISION, ActionSuspension::TypedContinuation)
        }
        _ => unreachable!(),
    };
    ActionContract {
        inputs,
        required_capabilities,
        allowed_program_kinds: RESOLUTION,
        visibility: ActionVisibility::RulesAuthority,
        suspension,
        base_work: 2,
        per_item_work: 1,
    }
}

/// Transfer selected hands to libraries. The mode adds either graveyards or a
/// shuffle and restock using the committed hand transfers.
pub(super) const fn move_hands_to_libraries_contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::PlayerSet, ValueType::Int],
        required_capabilities: &[Capability::ZoneMoveProposal, Capability::DrawProposal],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::RulesAuthority,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

/// Taps an object and, only if that changed its state, adds mana equal to its mana value.
pub(super) const fn tap_target_for_mana_value_contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Player, ValueType::Int],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::RulesAuthority,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

/// One option of an as-enters characteristics choice.
pub(super) const fn define_entry_characteristics_option_contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Int,
            ValueType::Int,
            ValueType::Bool,
            ValueType::Subtype,
            ValueType::Int,
        ],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Replacement],
        visibility: ActionVisibility::RulesAuthority,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

/// The observed-card procedure encoded in the third operand of `RevealedDraw`.
/// Ordinary type masks retain their established encoding; the explicit cast
/// alternative uses a disjoint negative discriminator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevealedDrawDisposition {
    DiscardUnlessCardTypes(u8),
    MayCastWithoutManaCost,
}
impl RevealedDrawDisposition {
    #[must_use]
    pub const fn operand(self) -> i64 {
        match self {
            Self::DiscardUnlessCardTypes(mask) => mask as i64,
            Self::MayCastWithoutManaCost => -1,
        }
    }
    pub fn from_operand(value: i64) -> Option<Self> {
        if value == -1 {
            Some(Self::MayCastWithoutManaCost)
        } else {
            u8::try_from(value)
                .ok()
                .filter(|mask| *mask != 0)
                .map(Self::DiscardUnlessCardTypes)
        }
    }
}

pub(super) const fn return_target_attached_contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Object],
        required_capabilities: &[
            Capability::TargetValidation,
            Capability::ZoneMoveProposal,
            Capability::StateQuery,
        ],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}
