//! Game-owned query contracts over the common instruction and verifier model.
use crate::{ActionKind, Capability, CapabilityIr, QueryKind, ValueType};

pub type QueryContract = QueryContractIr<ActionKind>;

/// The [`QueryKind::SpellManaSpent`] operand that asks for all mana spent,
/// colorless included. Zero asks for the most of one color, and one color bit
/// asks for that color.
pub const TOTAL_MANA_SPENT_SELECTOR: i64 = -1;
/// The selector of a permanent's payment that counts its colors.
pub const PERMANENT_DISTINCT_COLORS_SELECTOR: i64 = -2;
/// The selector of a payment that counts its snow mana.
pub const SNOW_MANA_SPENT_SELECTOR: i64 = -3;
/// The selector that counts the creatures that convoked a spell or the spell
/// that a permanent was (rule 702.51).
pub const CONVOKERS_SELECTOR: i64 = -4;

/// Read-only inputs and outputs, capability ownership, and deterministic work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryContractIr<A> {
    pub inputs: &'static [ValueType],
    pub output: ValueType,
    pub capability: Option<CapabilityIr<A>>,
    /// Charged in addition to the common query base price. Execution must honor
    /// the same bound, including any game-owned collection traversal.
    pub maximum_additional_work: u64,
}

/// Trusted query vocabulary supplied by a linked game module. This trait does
/// not admit arbitrary native code or define a cross-game wire-tag namespace.
pub trait ProgramQuery<A = ActionKind>: Copy + std::fmt::Debug + PartialEq + Eq {
    fn contract(self) -> QueryContractIr<A>;
}

impl ProgramQuery for QueryKind {
    fn contract(self) -> QueryContract {
        let (inputs, output, capability) = core_query_signature(self);
        QueryContract {
            inputs,
            output,
            capability,
            maximum_additional_work: if self == QueryKind::ObjectSetColorMask {
                // Read each of the five colors of every member at most once.
                u64::from(crate::MAXIMUM_BOUNDED_ITEMS) * 5
            } else if matches!(
                self,
                QueryKind::MeldCandidates
                    | QueryKind::PlayerGroupExtreme
                    | QueryKind::DistinctManaCosts
            ) {
                u64::from(crate::MAXIMUM_BOUNDED_ITEMS) * 4
            } else {
                0
            },
        }
    }
}

#[path = "query_contract_mana_symbols.rs"]
mod mana_symbols;
#[path = "query_contract_player.rs"]
mod player;

fn core_query_signature(kind: QueryKind) -> (&'static [ValueType], ValueType, Option<Capability>) {
    match kind {
        QueryKind::Permission => (&[ValueType::Player], ValueType::Bool, None),
        QueryKind::Restrictions => (&[ValueType::Object], ValueType::ObjectSet, None),
        QueryKind::Cost => (
            &[ValueType::Cost, ValueType::Player],
            ValueType::Cost,
            Some(Capability::CostCalculation),
        ),
        QueryKind::TargetLegal => (
            &[ValueType::Target],
            ValueType::Bool,
            Some(Capability::TargetValidation),
        ),
        QueryKind::Controller => (
            &[ValueType::Object],
            ValueType::Player,
            Some(Capability::ControllerQuery),
        ),
        QueryKind::Characteristics => (&[ValueType::Object], ValueType::Characteristics, None),
        QueryKind::Visibility => (
            &[ValueType::Object, ValueType::Player],
            ValueType::Visibility,
            None,
        ),
        QueryKind::Terminal => (&[], ValueType::Bool, None),
        QueryKind::OwnedCommandersOnBattlefieldOrCommand => commander_candidates_signature(),
        QueryKind::MeldCandidates => meld_candidates_signature(),
        QueryKind::ProposalAffectedIsSource => (
            &[ValueType::EventProposal, ValueType::Object],
            ValueType::Bool,
            Some(Capability::DamagePrevention),
        ),
        QueryKind::ProposalDamageAmount => (
            &[ValueType::EventProposal],
            ValueType::Int,
            Some(Capability::DamagePrevention),
        ),
        QueryKind::Owner => (
            &[ValueType::Target],
            ValueType::Player,
            Some(Capability::OwnerQuery),
        ),
        QueryKind::MatchingChosenColors => {
            state_query(&[ValueType::Object, ValueType::Object], ValueType::Int)
        }
        QueryKind::ObjectManaValue
        | QueryKind::SpellAnnouncedX
        | QueryKind::ObjectTimesKicked
        | QueryKind::ObjectToughness
        | QueryKind::ObjectPower
        | QueryKind::ObjectChosenBasicLandType
        | QueryKind::ObjectChosenColor
        | QueryKind::ObjectColorMask
        | QueryKind::ObjectEntryLifePaid
        | QueryKind::ObjectTimesMutated
        | QueryKind::ObjectCastingManaColors
        | QueryKind::ObjectExcessDamageThisTurn => object_integer_signature(),
        QueryKind::EmergeSacrificeToughness
        | QueryKind::ObjectCharacteristicCount
        | QueryKind::ObjectReferenceCounterCount
        | QueryKind::CreatorCounterCount => {
            state_query(&[ValueType::Object, ValueType::Int], ValueType::Int)
        }
        QueryKind::ObjectSetManaSymbols => mana_symbols::signature(),
        QueryKind::DistinctManaCosts | QueryKind::ObjectSetColorMask => {
            state_query(&[ValueType::ObjectSet], ValueType::Int)
        }
        QueryKind::ObjectOtherBattlefieldSubtypeCount
        | QueryKind::ObjectOtherControlledSubtypeCount => subtype_count_signature(),
        QueryKind::ObjectStoredInteger => state_query(
            &[ValueType::Object, ValueType::Int, ValueType::Int],
            ValueType::Int,
        ),
        QueryKind::AbilityActivationsThisTurn => {
            state_query(&[ValueType::Object, ValueType::Ability], ValueType::Int)
        }
        QueryKind::ObjectAttackedThisTurn
        | QueryKind::ObjectCouldAttackThisTurn
        | QueryKind::ObjectIsTapped
        | QueryKind::ObjectIsSuspended
        | QueryKind::ObjectIsSuspected
        | QueryKind::ObjectIsSnow
        | QueryKind::DepartedObjectHadCounters => {
            state_query(&[ValueType::Object], ValueType::Bool)
        }
        QueryKind::SpellCastDuringOwnMainPhase
        | QueryKind::GiftWasPromised
        | QueryKind::SpellWasKicked
        | QueryKind::SpellProwlPaid
        | QueryKind::SpellUsedTeamwork
        | QueryKind::VoidCondition => (&[], ValueType::Bool, Some(Capability::StateQuery)),
        QueryKind::ControlExchangePossible => state_query(&[ValueType::ObjectSet], ValueType::Bool),
        QueryKind::LibraryTopSharesSourceCreatureType
        | QueryKind::ObjectDealtDamageToOpponentThisTurn
        | QueryKind::ProtectedByOpponent
        | QueryKind::ObjectContinuouslyControlledBySinceTurnStart
        | QueryKind::ObjectAcquiredByThisTurn => {
            state_query(&[ValueType::Object, ValueType::Player], ValueType::Bool)
        }
        QueryKind::ObjectContinuouslyControlledSinceTimestamp => state_query(
            &[ValueType::Object, ValueType::Player, ValueType::Int],
            ValueType::Bool,
        ),
        QueryKind::TargetHasKeyword | QueryKind::TargetHasColors => {
            state_query(&[ValueType::Target, ValueType::Int], ValueType::Bool)
        }
        QueryKind::OpponentOfPlayer => state_query(&[ValueType::Player], ValueType::Player),
        QueryKind::PlayerSeatedAfter => {
            state_query(&[ValueType::Player, ValueType::Int], ValueType::Player)
        }
        QueryKind::PlayerHasCitysBlessing
        | QueryKind::PlayerCelebration
        | QueryKind::PlayerGainedLifeThisTurn
        | QueryKind::PlayerPermanentLeftBattlefieldThisTurn
        | QueryKind::PlayerAttackedThisTurn
        | QueryKind::PlayerControlsSnowSwamp
        | QueryKind::PlayerControlsOwnCommander => player::predicate_signature(),
        QueryKind::PlayersAreOpponents
        | QueryKind::SamePlayer
        | QueryKind::PlayerAttacksPlayer
        | QueryKind::PlayerAttackedPlayerThisTurn
        | QueryKind::PlayerAttackedPlayerLastTurn => {
            state_query(&[ValueType::Player, ValueType::Player], ValueType::Bool)
        }
        QueryKind::SourceCanTransform | QueryKind::TargetIsSnow => {
            state_query(&[ValueType::Target], ValueType::Bool)
        }
        QueryKind::ObjectBlockedOrWasBlockedSinceLastUpkeep => {
            state_query(&[ValueType::Target, ValueType::Player], ValueType::Bool)
        }
        QueryKind::ActivePlayer
        | QueryKind::RememberedPlayer
        | QueryKind::GiftRecipient
        | QueryKind::ModeChooser => {
            (&[], ValueType::Player, Some(Capability::StateQuery))
        }
        QueryKind::OpponentsAtLeast | QueryKind::TurnWindow => {
            state_query(&[ValueType::Player, ValueType::Int], ValueType::Bool)
        }
        QueryKind::ControlledPermanentThreshold => state_query(
            &[
                ValueType::Target,
                ValueType::Player,
                ValueType::Int,
                ValueType::Bool,
                ValueType::Bool,
                ValueType::Bool,
                ValueType::Int,
            ],
            ValueType::Bool,
        ),
        QueryKind::AnyPlayerLifeAtMost | QueryKind::SpellCastTest => (
            &[ValueType::Int],
            ValueType::Bool,
            Some(Capability::StateQuery),
        ),
        QueryKind::ObjectOwner => (
            &[ValueType::Object],
            ValueType::Player,
            Some(Capability::OwnerQuery),
        ),
        QueryKind::PlayerNonhandSpellsCastThisTurn
        | QueryKind::PlayerOpponentsAttackedThisCombat
        | QueryKind::ControlledCreatureDistinctPowerCount
        | QueryKind::PlayerHandSize
        | QueryKind::PlayerCardsDrawnThisTurn
        | QueryKind::ControlledPermanentColorCount
        | QueryKind::ControlledBasicLandTypeCount
        | QueryKind::OpponentsDamageThisTurn
        | QueryKind::OpponentsCardsDrawnThisTurn
        | QueryKind::PlayerDamageThisTurn
        | QueryKind::PlayerLifeGainedThisTurn
        | QueryKind::PlayerGraveyardCardTypeCount
        | QueryKind::PlayerPartySize
        | QueryKind::OpponentCount
        | QueryKind::PlayerLifeTotal
        | QueryKind::PlayerStartingLife
        | QueryKind::PlayerSpeed
        | QueryKind::ControlledSnowLandCount => player::integer_signature(),
        QueryKind::PlayerExtreme | QueryKind::PlayerCounterExtreme => state_query(
            &[
                ValueType::Player,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
            ValueType::Int,
        ),
        QueryKind::PlayerGroupExtreme => state_query(
            &[
                ValueType::ObjectSet,
                ValueType::Player,
                ValueType::Int,
                ValueType::Int,
            ],
            ValueType::Int,
        ),
        QueryKind::ControlledCreaturesPowerAtLeastCount
        | QueryKind::ControlledBasicLandCount
        | QueryKind::ControllerDevotion
        | QueryKind::ControlledPermanentCount
        | QueryKind::ControlledCreaturesWithCounterCount
        | QueryKind::FilteredCreatureDeathsThisTurn
        | QueryKind::PlayerSpellsCastThisTurn
        | QueryKind::PlayerFact
        | QueryKind::PlayerDamageByPermanentTypeThisTurn => (
            &[ValueType::Player, ValueType::Int],
            ValueType::Int,
            Some(Capability::StateQuery),
        ),
        QueryKind::ObjectCounterCount
        | QueryKind::ObjectsAboveSourceByCardTypeCount
        | QueryKind::ObjectDirectlyAboveSourceByCardTypeCount => (
            &[ValueType::Target, ValueType::Int],
            ValueType::Int,
            Some(Capability::StateQuery),
        ),
        QueryKind::DamageUntilLethalFromResolving
        | QueryKind::TargetPower
        | QueryKind::TargetToughness
        | QueryKind::TargetManaValue => (
            &[ValueType::Target],
            ValueType::Int,
            Some(Capability::StateQuery),
        ),
        QueryKind::DamageUntilLethal => (
            &[ValueType::Target, ValueType::Object],
            ValueType::Int,
            Some(Capability::StateQuery),
        ),
        QueryKind::ObjectInRegion => object_region_signature(ValueType::Bool),
        QueryKind::ObjectInSet => (
            &[ValueType::Object, ValueType::ObjectSet],
            ValueType::Bool,
            Some(Capability::StateQuery),
        ),
        QueryKind::TargetObject => (
            &[ValueType::Target],
            ValueType::Object,
            Some(Capability::StateQuery),
        ),
        QueryKind::ImmediateSuccessorInRegion => object_region_signature(ValueType::Object),
        QueryKind::CurrentObject
        | QueryKind::GrantingObject
        | QueryKind::ObjectInformation
        | QueryKind::ImmediateSuccessor
        | QueryKind::AttachedObject
        | QueryKind::ChosenObject => (
            &[ValueType::Object],
            ValueType::Object,
            Some(Capability::StateQuery),
        ),
        QueryKind::ResolvingSourceCounterCount
        | QueryKind::SpellManaSpent
        | QueryKind::PermanentCastingMana => (
            &[ValueType::Int],
            ValueType::Int,
            Some(Capability::StateQuery),
        ),
        QueryKind::ConjuredSince => state_query(&[ValueType::Int], ValueType::ObjectSet),
        QueryKind::IntensityAdded => state_query(&[ValueType::Object], ValueType::Int),
        QueryKind::AttachedObjects => state_query(&[ValueType::Object], ValueType::ObjectSet),
        QueryKind::SacrificeableObjects => {
            state_query(&[ValueType::ObjectSet], ValueType::ObjectSet)
        }
        QueryKind::ConjureMark
        | QueryKind::CreaturesDiedThisTurn
        | QueryKind::SpellManaColorsSpent
        | QueryKind::ActivationManaColorsSpent
        | QueryKind::ActivationManaColorMask
        | QueryKind::SpellTimesKicked
        | QueryKind::AbilityResolutionsThisTurn => {
            (&[], ValueType::Int, Some(Capability::StateQuery))
        }
        QueryKind::AbilityActionUntaken => state_query(&[ValueType::Ability], ValueType::Bool),
        QueryKind::ChosenAnchorWord | QueryKind::ObjectCastTest => {
            state_query(&[ValueType::Object, ValueType::Int], ValueType::Bool)
        }
        // The target, the ability, its target group and the announced total.
        QueryKind::AnnouncedShare => state_query(
            &[
                ValueType::Target,
                ValueType::Ability,
                ValueType::Int,
                ValueType::Int,
            ],
            ValueType::Int,
        ),
        QueryKind::DefendingPlayer | QueryKind::AttachedPlayer | QueryKind::ChosenPlayer => {
            state_query(&[ValueType::Object], ValueType::Player)
        }
        QueryKind::AttackedRecipient | QueryKind::ObjectAsTarget => {
            state_query(&[ValueType::Object], ValueType::Target)
        }
        QueryKind::SoleObject => (
            &[ValueType::ObjectSet],
            ValueType::Object,
            Some(Capability::StateQuery),
        ),
        QueryKind::TargetController => (
            &[ValueType::Target],
            ValueType::Player,
            Some(Capability::StateQuery),
        ),
        QueryKind::TargetMatchesCharacteristics => (
            &[ValueType::Target, ValueType::Int, ValueType::Int],
            ValueType::Bool,
            Some(Capability::StateQuery),
        ),
        QueryKind::ObjectHasCardName => object_card_name_signature(),
        QueryKind::TargetSetSize => (&[ValueType::TargetSet], ValueType::Int, None),
        QueryKind::ObjectSetSize => (&[ValueType::ObjectSet], ValueType::Int, None),
        QueryKind::CounterKindTag => (&[ValueType::CounterKind], ValueType::Int, None),
        QueryKind::PlayerSetSize => (&[ValueType::PlayerSet], ValueType::Int, None),
        QueryKind::SpellObjectTarget => (
            &[ValueType::Object],
            ValueType::ObjectSet,
            Some(Capability::StateQuery),
        ),
        QueryKind::AttachableToHost => (
            &[ValueType::ObjectSet, ValueType::ObjectSet],
            ValueType::ObjectSet,
            Some(Capability::StateQuery),
        ),
        QueryKind::StackCopiesOfCards | QueryKind::CounterableCount => (
            &[ValueType::ObjectSet],
            ValueType::Int,
            Some(Capability::StateQuery),
        ),
        QueryKind::PlayerCopies => (
            &[ValueType::Player, ValueType::Int],
            ValueType::PlayerSet,
            None,
        ),
        QueryKind::PlayerCount => (
            &[ValueType::Player, ValueType::PlayerSet],
            ValueType::Int,
            None,
        ),
        QueryKind::PlayerLifeMayBecome => {
            (&[ValueType::Player, ValueType::Int], ValueType::Bool, None)
        }
        QueryKind::PlayerInSet => (
            &[ValueType::Player, ValueType::PlayerSet],
            ValueType::Bool,
            None,
        ),
        QueryKind::RegionObjectCount => (
            &[ValueType::Region],
            ValueType::Int,
            Some(Capability::RegionQuery),
        ),
    }
}

fn state_query(
    inputs: &'static [ValueType],
    output: ValueType,
) -> (&'static [ValueType], ValueType, Option<Capability>) {
    (inputs, output, Some(Capability::StateQuery))
}

fn object_integer_signature() -> (&'static [ValueType], ValueType, Option<Capability>) {
    (
        &[ValueType::Object],
        ValueType::Int,
        Some(Capability::StateQuery),
    )
}

fn object_region_signature(
    output: ValueType,
) -> (&'static [ValueType], ValueType, Option<Capability>) {
    (
        &[ValueType::Object, ValueType::Region],
        output,
        Some(Capability::StateQuery),
    )
}

fn subtype_count_signature() -> (&'static [ValueType], ValueType, Option<Capability>) {
    (
        &[ValueType::Object, ValueType::Subtype],
        ValueType::Int,
        Some(Capability::StateQuery),
    )
}

fn meld_candidates_signature() -> (&'static [ValueType], ValueType, Option<Capability>) {
    (
        &[
            ValueType::Object,
            ValueType::Player,
            ValueType::Ability,
            ValueType::Bool,
        ],
        ValueType::ObjectSet,
        Some(Capability::StateQuery),
    )
}

fn object_card_name_signature() -> (&'static [ValueType], ValueType, Option<Capability>) {
    (
        &[ValueType::Object, ValueType::CardName],
        ValueType::Bool,
        Some(Capability::StateQuery),
    )
}

fn commander_candidates_signature() -> (&'static [ValueType], ValueType, Option<Capability>) {
    (
        &[ValueType::Player],
        ValueType::ObjectSet,
        Some(Capability::StateQuery),
    )
}
