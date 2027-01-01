//! Contracts for typed actions that create continuous or replacement effects.

#[path = "champion_action_contract.rs"]
mod champion;

use super::{
    ActionContract, ActionKind, ActionSuspension, ActionVisibility, Capability, ProgramKind,
    ValueType,
};

pub(super) const fn contract(kind: ActionKind) -> ActionContract {
    match kind {
        ActionKind::Embalm => crate::embalm_action_contract::contract(),
        ActionKind::RollDice | ActionKind::RollKeepHighest => {
            coins_or_dice(&[ValueType::Player, ValueType::Int, ValueType::Int])
        }
        ActionKind::FlipUntilLoss => coins_or_dice(&[ValueType::Player]),
        ActionKind::FlipCoins | ActionKind::FlipCalledCoins | ActionKind::RollDie => {
            coins_or_dice(&[ValueType::Player, ValueType::Int])
        }
        ActionKind::TakeAbilityAction => take_ability_action(),
        ActionKind::PlanarAction | ActionKind::OpenAttraction => planar_or_attraction(),
        ActionKind::PlanarDeckCards => planar_deck_cards(),
        ActionKind::RecordGivenGift => record_given_gift(),
        ActionKind::MakeDayOrNight => ActionContract {
            inputs: &[ValueType::Bool],
            required_capabilities: &[],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 1,
        },
        ActionKind::RequireAttackAtPlayer => ActionContract {
            inputs: &[ValueType::Target, ValueType::Target],
            ..status_change()
        },
        ActionKind::ExchangeLifeTotals => ActionContract {
            inputs: &[ValueType::Player, ValueType::Player, ValueType::Int],
            required_capabilities: &[Capability::LifeChangeProposal],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 2,
            per_item_work: 2,
        },
        ActionKind::RequireSourceAttackAtRandomOpponent => ActionContract {
            inputs: &[],
            required_capabilities: &[],
            allowed_program_kinds: &[ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 2,
            per_item_work: 2,
        },
        ActionKind::PlaceRandomMissingCounter => ActionContract {
            inputs: &[ValueType::Object, ValueType::Int],
            required_capabilities: &[Capability::CounterChangeProposal, Capability::StateQuery],
            allowed_program_kinds: &[ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 2,
            per_item_work: 3,
        },
        ActionKind::Devour => super::devour_action_contract::contract(),
        ActionKind::VentureIntoDungeon => super::venture_action_contract::contract(),
        ActionKind::CreateContinuousEffect
        | ActionKind::CreateReplacementEffect
        | ActionKind::ReplaceNextGameLoss
        | ActionKind::AttachmentContinuousEffect => program_effect(),
        // The object, the battlefield, its controller, and the two operands
        // of an ordinary continuous effect.
        ActionKind::EntryContinuousEffect => ActionContract {
            inputs: &[
                ValueType::Target,
                ValueType::Region,
                ValueType::Player,
                ValueType::Ability,
                ValueType::Duration,
            ],
            ..program_effect()
        },
        ActionKind::WinIfArtifactNameGroupAtLeast => artifact_name_group_win(),
        ActionKind::AttachmentTapState => ActionContract {
            inputs: &[ValueType::Bool],
            required_capabilities: &[Capability::TapStateProposal],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::RulesAuthority,
            suspension: ActionSuspension::Never,
            base_work: 2,
            per_item_work: 1,
        },
        ActionKind::CopyStackObject | ActionKind::CasualtyLoyaltyCopy => ActionContract {
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            ..copy_source_spell()
        },
        // The keyword resolves this one instruction. The program holds no
        // decision: the choice to copy is the trigger's "may" (rule 603.5),
        // and the copy asks for the new targets and the opponent.
        ActionKind::DemonstrateCopy => ActionContract {
            inputs: &[ValueType::Object],
            required_capabilities: &[super::Capability::ZoneMoveProposal],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 2,
            per_item_work: 1,
        },
        // The evaluator does not pause here: the choice of new targets for the
        // copy follows the whole program.
        ActionKind::CopyResolvingSpell => ActionContract {
            inputs: &[ValueType::Player],
            required_capabilities: &[
                super::Capability::PlayerDecision,
                super::Capability::ZoneMoveProposal,
            ],
            allowed_program_kinds: &[ProgramKind::Resolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 2,
            per_item_work: 1,
        },
        ActionKind::CopyStackObjectForEach => ActionContract {
            inputs: &[ValueType::Object, ValueType::Player, ValueType::Bool],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            ..copy_source_spell()
        },
        ActionKind::SearchBasicLandToBattlefield => search_basic_land_to_battlefield(),
        ActionKind::RestrictObjectUntap => object_untap_restriction(),
        ActionKind::TransformObject | ActionKind::BecomeSaddled | ActionKind::TurnFaceDown => {
            status_change()
        }
        ActionKind::AdvanceClassLevel | ActionKind::Specialize => ActionContract {
            inputs: &[ValueType::Target, ValueType::Int],
            ..status_change()
        },
        ActionKind::Amass => amass(),
        ActionKind::Monstrosity | ActionKind::Renown => {
            super::monstrosity_action_contract::contract()
        }
        ActionKind::JobSelect => crate::job_select_action_contract::contract(),

        ActionKind::TokenCreationWithSourceAttachment => {
            super::creation_attachment_action_contract::contract()
        }
        ActionKind::TokenCreationAttached | ActionKind::ReflexiveAttachedCreation => {
            crate::attached_creation_contract::contract(kind)
        }
        ActionKind::CreateTokenWithAttachmentCounters => attachment_counter_creation(),
        ActionKind::CreateTokensByChosenSubtype => ActionContract {
            // Object with the recorded type, creator, count, color from the
            // creating instruction. A creation size may follow.
            inputs: &[
                ValueType::Object,
                ValueType::Player,
                ValueType::Int,
                ValueType::Int,
            ],
            required_capabilities: &[Capability::CreateTokenProposal, Capability::StateQuery],
            ..attachment_counter_creation()
        },
        ActionKind::CreateTokensWithEntryCounters => counted_creation(),
        ActionKind::AuraReturn => crate::attached_aura_return_contract::contract(),
        ActionKind::ExertObject => exert_object(),
        ActionKind::Awaken => crate::awaken_action_contract::contract(),
        ActionKind::Earthbend => ActionContract {
            inputs: &[
                ValueType::Target,
                ValueType::Int,
                ValueType::Ability,
                ValueType::Int,
            ],
            required_capabilities: &[super::Capability::CounterChangeProposal],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 5,
            per_item_work: 1,
        },
        ActionKind::Incubate => super::incubate_contract::contract(),
        ActionKind::CreateTokensSeparately => ActionContract {
            inputs: &[ValueType::Definition, ValueType::Player, ValueType::Int],
            required_capabilities: &[Capability::CreateTokenProposal],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 1,
        },
        ActionKind::ReboundChoice => super::decision_contract::contract(kind),
        ActionKind::PrepareObject => ActionContract {
            allowed_program_kinds: &[
                ProgramKind::Resolution,
                ProgramKind::TriggerResolution,
                ProgramKind::Replacement,
            ],
            ..status_change()
        },
        ActionKind::ZoneMoveWithTapState => ActionContract {
            inputs: &[
                ValueType::Target,
                ValueType::Region,
                ValueType::Player,
                ValueType::Bool,
            ],
            required_capabilities: &[super::Capability::ZoneMoveProposal],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 2,
            per_item_work: 1,
        },
        ActionKind::PlaceTargetAtLibraryBottom => ActionContract {
            inputs: &[ValueType::Target, ValueType::Region, ValueType::Player],
            required_capabilities: &[super::Capability::ZoneMoveProposal],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 2,
            per_item_work: 1,
        },
        ActionKind::PlaceTargetInLibraryFromTop => ActionContract {
            inputs: &[
                ValueType::Target,
                ValueType::Region,
                ValueType::Player,
                ValueType::Int,
            ],
            required_capabilities: &[super::Capability::ZoneMoveProposal],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 2,
            per_item_work: 1,
        },
        ActionKind::RelocateObject => relocation(),
        ActionKind::PlotCard | ActionKind::PlotLibraryTop => {
            crate::plot_action_contract::contract(kind)
        }
        ActionKind::PutAttackingWithChoice => ActionContract {
            inputs: &[ValueType::Target, ValueType::Region, ValueType::Player],
            required_capabilities: &[super::Capability::ZoneMoveProposal],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 4,
            per_item_work: 1,
        },
        ActionKind::PutAttackingPlayer => ActionContract {
            inputs: &[
                ValueType::Target,
                ValueType::Region,
                ValueType::Player,
                ValueType::Player,
            ],
            required_capabilities: &[super::Capability::ZoneMoveProposal],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 4,
            per_item_work: 1,
        },
        // The cards, the permanent to attach to, and whether each card enters
        // under its owner's control rather than the ability controller's.
        ActionKind::AttachedEntry => ActionContract {
            inputs: &[ValueType::ObjectSet, ValueType::Object, ValueType::Bool],
            required_capabilities: &[super::Capability::ZoneMoveProposal],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 4,
            per_item_work: 4,
        },
        // The cards, the permanents that each can be attached to, and whether
        // each enters under its owner's control.
        ActionKind::AttachedEntryAmongSet => ActionContract {
            inputs: &[ValueType::ObjectSet, ValueType::ObjectSet, ValueType::Bool],
            required_capabilities: &[super::Capability::ZoneMoveProposal],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 4,
            per_item_work: 4,
        },
        // The cards and whether each enters under its owner's control. Each
        // further group is a subset of the cards: alone, those that enter
        // tapped; followed by a counter kind and number, those that enter with
        // the counters.
        ActionKind::ConditionalEntry => ActionContract {
            inputs: &[ValueType::ObjectSet, ValueType::Bool],
            required_capabilities: &[
                super::Capability::ZoneMoveProposal,
                super::Capability::CounterChangeProposal,
            ],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 4,
            per_item_work: 4,
        },
        ActionKind::MoveResolvingSpell => ActionContract {
            inputs: &[ValueType::Int],
            required_capabilities: &[super::Capability::ZoneMoveProposal],
            allowed_program_kinds: &[ProgramKind::Resolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 1,
        },
        ActionKind::PutTappedAttacking => tapped_attacking(),
        ActionKind::Unearth => unearth(),
        ActionKind::CounteredObjectRelocation => countered_relocation(),
        ActionKind::DistributeCounters => distribute_counters(),
        ActionKind::Populate => populate(),
        ActionKind::PerformBlight | ActionKind::Proliferate => proliferate(),
        ActionKind::CreateDyingCreatureExileReplacement => dying_creature_exile(),
        ActionKind::CreateDepartureExileReplacement => departure_exile(),
        ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient => damage_result_life_gain(),
        ActionKind::PutEntryCounters => entry_counters(),
        ActionKind::GrantEntryKeyword | ActionKind::GrantEntryAbility => grant_entry_trait(),
        ActionKind::MoveAttachedObject | ActionKind::RelocateAttachedObjectWithTapState => {
            attached_object_move()
        }
        ActionKind::PositionAttachedObjectInLibrary => attached_object_library_position(),
        ActionKind::Phasing => target_phase_out_until_next_untap(),
        ActionKind::PhaseOutAttachedObjectUntilNextUntap => {
            attached_object_phase_out_until_next_untap()
        }
        ActionKind::ProduceColoredMana => produce_colored_mana(),
        ActionKind::MarkLandWithCounteredBasicLandType => countered_basic_land_type(),
        ActionKind::ManifestCards => manifest_cards(),
        ActionKind::CompleteManifestDread => complete_manifest_dread(),
        ActionKind::ManifestFromInspectedLibraryTop => manifest_dread(),
        ActionKind::Fight => fight(),
        ActionKind::CreateMarkedLandCounterCleanup => marked_land_counter_cleanup(),
        ActionKind::CreateRandomPileBlockDeclarationReplacement => {
            random_pile_block_declaration_replacement()
        }
        ActionKind::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount => {
            destroy_targets_then_mass_damage()
        }
        ActionKind::DamageControllerWhenSourceDestroyed => {
            destroy_source_then_damage_controller_if_destroyed()
        }
        ActionKind::ArmDelayedTriggerAfterTargetDestruction => destroy_then_arm_if_destroyed(),
        _ => unreachable!(),
    }
}

const fn take_ability_action() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Ability],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}

const fn planar_or_attraction() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Int],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}

const fn planar_deck_cards() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::ObjectSet, ValueType::Int],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}

const fn record_given_gift() -> ActionContract {
    ActionContract {
        inputs: &[],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}

const fn unearth() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Target,
            ValueType::Region,
            ValueType::Player,
            ValueType::Ability,
        ],
        required_capabilities: &[super::Capability::ZoneMoveProposal],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 4,
        per_item_work: 1,
    }
}

/// The coins or dice of one player.
const fn coins_or_dice(inputs: &'static [ValueType]) -> ActionContract {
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

/// A move of objects that takes counters with it.
const fn countered_relocation() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Target,
            ValueType::Region,
            ValueType::Player,
            ValueType::Ability,
            ValueType::Int,
            ValueType::Bool,
            ValueType::Bool,
            ValueType::Int,
            ValueType::Int,
            ValueType::Bool,
        ],
        required_capabilities: &[
            super::Capability::ZoneMoveProposal,
            super::Capability::CounterChangeProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 5,
        per_item_work: 1,
    }
}

/// A move of one object.
const fn relocation() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Target,
            ValueType::Region,
            ValueType::Player,
            ValueType::Ability,
            ValueType::Int,
            ValueType::Bool,
            ValueType::Bool,
        ],
        required_capabilities: &[super::Capability::ZoneMoveProposal],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 4,
        per_item_work: 1,
    }
}

/// A creature that enters tapped and attacking.
const fn tapped_attacking() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Target,
            ValueType::Region,
            ValueType::Player,
            ValueType::Target,
            ValueType::Player,
        ],
        required_capabilities: &[super::Capability::ZoneMoveProposal],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 4,
        per_item_work: 1,
    }
}

const fn fight() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Target],
        required_capabilities: &[super::Capability::DamageProposal],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 2,
    }
}

/// Repeated non-target selection of any number of permanents and players.
const fn proliferate() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Int],
        required_capabilities: &[
            super::Capability::PlayerDecision,
            super::Capability::CounterChangeProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn produce_colored_mana() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Color, ValueType::Int],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        ..attached_object_phase_out_until_next_untap()
    }
}

const fn complete_manifest_dread() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::PlayerSet, ValueType::ObjectSet],
        per_item_work: 4,
        ..manifest_cards()
    }
}

const fn grant_entry_trait() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Int],
        ..entry_counters()
    }
}

const fn manifest_dread() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player],
        required_capabilities: &[
            super::Capability::ZoneMoveProposal,
            super::Capability::PlayerDecision,
            super::Capability::RegionQuery,
            super::Capability::CandidateSelection,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::RulesAuthority,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 2,
    }
}

const fn manifest_cards() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::ObjectSet, ValueType::Player],
        required_capabilities: &[super::Capability::ZoneMoveProposal],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::RulesAuthority,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 2,
    }
}

pub(super) const fn status_change() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn amass() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Int, ValueType::Subtype],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 4,
        per_item_work: 1,
    }
}

const fn destroy_then_arm_if_destroyed() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Target,
            ValueType::Ability,
            ValueType::Bool,
            ValueType::Duration,
        ],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::RulesAuthority,
        suspension: ActionSuspension::Never,
        base_work: 3,
        per_item_work: 1,
    }
}

const fn random_pile_block_declaration_replacement() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::RulesAuthority,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn program_effect() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Ability, ValueType::Duration],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::RulesAuthority,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn object_untap_restriction() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Duration],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn dying_creature_exile() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Duration],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn departure_exile() -> ActionContract {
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

const fn damage_result_life_gain() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Player,
            ValueType::DamageResult,
            ValueType::Target,
        ],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn entry_counters() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Int, ValueType::Int],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Replacement],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn attached_object_move() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Target,
            ValueType::Region,
            ValueType::Player,
            ValueType::Bool,
        ],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn attached_object_library_position() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Int],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn attached_object_phase_out_until_next_untap() -> ActionContract {
    ActionContract {
        inputs: &[],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn countered_basic_land_type() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Int, ValueType::Int],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 3,
        per_item_work: 1,
    }
}

const fn marked_land_counter_cleanup() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Int],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::RulesAuthority,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn destroy_targets_then_mass_damage() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::TargetSet],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 3,
        per_item_work: 2,
    }
}

const fn destroy_source_then_damage_controller_if_destroyed() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Target,
            ValueType::Player,
            ValueType::Bool,
            ValueType::Int,
        ],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 3,
        per_item_work: 1,
    }
}

/// Gives each target of one divided target group the share of a total that its
/// controller announced: the target set, counter kind, total and group ordinal.
const fn distribute_counters() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::TargetSet,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
        ],
        required_capabilities: &[super::Capability::CandidateSelection],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}

const fn populate() -> ActionContract {
    ActionContract {
        required_capabilities: &[
            super::Capability::PlayerDecision,
            super::Capability::CreateTokenProposal,
        ],
        ..proliferate()
    }
}

const fn search_basic_land_to_battlefield() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Bool],
        required_capabilities: &[
            super::Capability::CandidateSelection,
            super::Capability::PlayerDecision,
            super::Capability::RegionQuery,
            super::Capability::ZoneMoveProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::ControllerPrivate,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 4,
        per_item_work: 1,
    }
}

/// Movement followed by Magic's suspected designation on the moved incarnation.
pub(super) const fn relocate_suspected() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Region, ValueType::Player],
        required_capabilities: &[super::Capability::ZoneMoveProposal],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 3,
        per_item_work: 1,
    }
}

pub(super) const fn drain_opponent_life() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::PlayerSet, ValueType::Player, ValueType::Int],
        required_capabilities: &[
            super::Capability::LifeChangeProposal,
            super::Capability::StateQuery,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}

const fn copy_source_spell() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Object, ValueType::Int],
        required_capabilities: &[
            super::Capability::PlayerDecision,
            super::Capability::ZoneMoveProposal,
        ],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

const fn target_phase_out_until_next_untap() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        ..attached_object_phase_out_until_next_untap()
    }
}

const fn exert_object() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Player],
        allowed_program_kinds: &[
            ProgramKind::ActivatedCost,
            ProgramKind::Resolution,
            ProgramKind::TriggerResolution,
        ],
        ..status_change()
    }
}

pub(super) const fn champion() -> ActionContract {
    champion::contract()
}

/// CR 702.55 exiles a captured graveyard incarnation haunting its legal target.
pub(super) const fn haunt() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Object, ValueType::Target],
        required_capabilities: &[super::Capability::ZoneMoveProposal],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 3,
        per_item_work: 1,
    }
}

const fn artifact_name_group_win() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Int],
        required_capabilities: &[super::Capability::StateQuery],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 5,
        per_item_work: 1,
    }
}

/// Tokens that enter with counters of an instruction: the definition, the
/// controller, the number of tokens, the kind of counter and its number.
/// The optional object is what each token is a copy of.
const fn counted_creation() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Definition,
            ValueType::Player,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
        ],
        ..attachment_counter_creation()
    }
}

const fn attachment_counter_creation() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Object,
            ValueType::Definition,
            ValueType::Player,
            ValueType::Object,
        ],
        required_capabilities: &[
            super::Capability::CreateTokenProposal,
            super::Capability::CounterChangeProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 4,
        per_item_work: 1,
    }
}
