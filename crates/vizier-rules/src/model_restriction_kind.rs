//! Rule-level meanings of the static restriction programs.
use super::{Capability, CapabilityIr, ValueType};

tagged_kinds! {
    tag = u8;
    /// Rule-level meanings emitted by declarative static-restriction programs.
    ///
    /// Restrictions are distinct from characteristic contributions: they constrain
    /// legal actions, turn processing, or event handling without changing an
    /// object's derived characteristics. Each kind owns its exact operand schema.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum RestrictionKind {
        AdditionalBlockCapacity = 1,
        /// One additional block for each Equipment currently attached to the source.
        BlockCapacityPerEquipment = 250,
        CantAttackUnlessDefenderControlsBasicLand = 2,
        CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast = 49,
        AttacksEachCombatIfAble = 3,
        CantBeBlockedByWalls = 4,
        CantBlockAttackerPowerAtLeast = 5,
        DoesNotUntapSource = 6,
        DoesNotUntapAttachedObject = 7,
        DoesNotUntapCreaturePowerAtLeast = 8,
        UntapMaximum = 9,
        PlayersSkipUntapSteps = 10,
        /// An untap limit on another set of permanents, or for another set of
        /// players, than `UntapMaximum` states.
        UntapMaximumOf = 177,
        /// The colored units of the cost adjustment before this are taken
        /// only by a caster who pays this much life.
        SpellCostChangeLife = 178,
        CantPhaseIn = 212,
        CantPhaseOut = 213,
        OptionalSkipTurnWhileTapped = 11,
        OptionalSkipDrawDuringDrawStep = 12,
        /// The controller reveals the first card they draw each turn.
        RevealFirstDrawEachTurn = 185,
        /// The same, on the controller's own turns.
        RevealFirstDrawOnOwnTurns = 186,
        /// "You may reveal the first card you draw each turn as you draw it."
        MayRevealFirstDrawEachTurn = 187,
        MaximumHandSize = 13,
        DiscardMayTopdeck = 14,
        CantLoseForLifeTotal = 15,
        ControllerPlaneswalkersKeepZeroLoyalty = 163,
        ReplaceLifeGainWithDraw = 16,
        BlockableOnlyByWalls = 17,
        MustBeBlockedByAllAble = 18,
        CanAttackAsThoughNoDefender = 19,
        CanAttackAsThoughHaste = 20,
        CanAttackAsThoughHasteUnlessEnteredThisTurn = 53,
        UnlimitedLandPlays = 21,
        ManaSpendAs = 22,
        /// A player spends mana as though it were of any color, or of any
        /// type, for every payment. The operands are whether every player is
        /// named and whether the types are (rule 609.4b).
        ManaSpendAsAny = 175,
        SpellCostIncrease = 23,
        SpellCostReduction = 63,
        ActivatedAbilityCostIncrease = 24,
        CounterBackedSelfPrevention = 25,
        RedirectUnblockedCombatDamageToSource = 26,
        DoesNotUntapPermanentTypeAndColor = 27,
        DoesNotUntapPermanentTypeAndBasicLandType = 46,
        DoesNotUntapCreatureWithoutKeyword = 47,
        DamageInterception = 28,
        CantBeBlockedByPermanentTypes = 29,
        LandwalkSubtype = 30,
        SubtypeDamageInterception = 31,
        MayChooseNotToUntapSource = 32,
        AuraAttachment = 33,
        ControllerChangeToOtherPlayer = 34,
        ActivatedAbilityCostModification = 35,
        CantBeTargetedByPermanentTypes = 36,
        CantCastSpellsOrPlayLandsFromOriginalExpansion = 37,
        PlayWithHandRevealed = 38,
        ReplaceDrawWithRevealTopCreature = 39,
        PlayersPlayWithHandsRevealed = 40,
        OpponentsPlayWithHandsRevealed = 103,
        PlayersPlayWithTopCardsRevealed = 115,
        ReplaceDrawWithRevealDeniableForLife = 41,
        DamageSourceColorOverride = 42,
        CantAttackUnlessControllerSacrificesLand = 43,
        SpellSacrificeSwampPerBlackManaSymbol = 44,
        ActivatedAbilitySacrificeSwampPerBlackManaSymbol = 45,
        ReplaceUntapWithCounterRemoval = 48,
        CantBlockAttackerPowerAtLeastUnlessPaid = 50,
        CantAttackUnlessOtherCreaturesAttack = 51,
        CantBlockUnlessOtherCreaturesBlock = 52,
        /// A selected creature may be declared as an attacker only by itself.
        AttacksAlone = 54,
        CantBeBlockedByColors = 55,
        CantBeBlockedByKeyword = 56,
        CantAttack = 57,
        DoesNotUntapPermanentTypeAndKeyword = 58,
        CardTypeDamageInterception = 59,
        LandManaProduction = 60,
        /// Replace the entire production of a land tapped for mana by one
        /// unit of the named kind (rules 106.12 and 614.1a).
        LandTapManaUnit = 229,
        CantAttackIfAttackedDuringControllersLastTurn = 61,
        CantCastSpellsWithPermanentType = 62,
        OptionalSkipDrawStepGainLife = 64,
        DoesNotUntapIfAttackedDuringControllersLastTurn = 65,
        PlayersCantPlayLands = 66,
        LandsCantEnterBattlefield = 67,
        CantBeTargetedBySpellsUnlessAttackedOrBlocked = 68,
        CantAttackUnlessControllerPays = 69,
        CantAttackUnlessControllerSacrificesBasicLands = 70,
        CantBlockAttackerColorPowerAtLeast = 71,
        SpellColoredCostIncrease = 72,
        CantBeTargetedByColor = 73,
        BlockableOnlyByWallsOrFlying = 74,
        BlockableOnlyByPermanentTypesOrColor = 75,
        OpponentsPermanentTypesEnterTapped = 76,
        CantBeBlockedByBlockerPowerAtLeast = 77,
        SnowLandwalkSubtype = 78,
        CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand = 79,
        PermanentsEnterTapped = 80,
        PermanentTypesEnterTapped = 81,
        SpellCantBeCountered = 82,
        OpponentsCantCastSpellsDuringControllersTurn = 83,
        LegendaryLandwalk = 84,
        NonbasicLandwalk = 85,
        SnowLandwalk = 86,
        TargetedActivatedAbilityCostModification = 87,
        SpellCostReductionWhenTargetingSource = 88,
        CanBlockAnyNumber = 89,
        MustBeBlockedByAllFlying = 90,
        MorphCostIncrease = 91,
        AffinityForPermanentType = 92,
        AffinityForSubtype = 93,
        AffinityForTokens = 94,
        CantBeBlocked = 95,
        LookAtLibraryTop = 96,
        CastLibraryTopSubtype = 97,
        SelfSpellCostReductionIfControllerAttacked = 98,
        CanBlockOnlyFlying = 99,
        CantBeBlockedByBlockerPowerAtMost = 100,
        CantActivateAbilities = 101,
        SplitSecond = 102,
        SelfSpellCostReductionIfOpponentCounters = 104,
        PlayersCantCastSpells = 105,
        SelfSpellCostReductionIfBargained = 106,
        CollectEvidenceAlternativeCost = 107,
        AdditionalLandPlays = 108,
        OpponentsCantCastSpellsWithManaValueAtMost = 109,
        BeginGameOnBattlefield = 110,
        Teamwork = 111,
        CantBeBlockedByMoreThanOne = 112,
        InstantSorcerySpellCostReduction = 113,
        ProtectionFromArtifacts = 114,
        Dredge = 116,
        PlayLibraryTopTypes = 117,
        RevealLibraryTop = 118,
        AllowControllerIgnoreAttachedRestrictions = 119,
        Companion = 120,
        ControllerHasHexproof = 121,
        /// "Players gain hexproof": each player has it (rule 702.11c).
        PlayersHaveHexproof = 162,
        /// Damage dealt to the controller does not cause them to lose life
        /// (rule 120.3a).
        ControllerDamageKeepsLife = 160,
        /// The controller gains life from radiation in place of the loss.
        ControllerGainsLifeFromRadiation = 254,
        /// The spells and abilities of the controller ignore the hexproof of
        /// that player's opponents (rule 702.11b).
        ControllerIgnoresOpponentsHexproof = 183,
        /// As above, for the creatures of the opponents alone.
        ControllerIgnoresOpponentsCreatureHexproof = 184,
        CantBeBlockedByLowerPower = 122,
        /// Lethal damage to the selected creature is measured against its power.
        LethalDamageUsesPower = 234,
        MustBeBlockedIfAble = 124,
        SelfSpellCostReductionIfTargetsTappedCreature = 125,
        MayAssignCombatDamageAsUnblocked = 126,
        FlashWithCleanupSacrifice = 127,
        /// The mana that can pay for this spell (CR 601.2h): none, or what
        /// one kind of permanent produced.
        SpellPaidOnlyWith = 176,
        PlayLandsFromGraveyard = 128,
        /// The controller gets one more ballot in each vote, which the operand
        /// 1 lets that player leave empty.
        AdditionalVote = 129,
        /// Increase the source controller's devotion once for each queried
        /// color or combination (rule 700.5). One positive integer.
        ControllerDevotionBonus = 233,
        IncreaseLifeGain = 130,
        CantBeBlockedExceptByThreeOrMore = 131,
        /// Any block must include every creature the defending player controls.
        BlockedOnlyByAll = 232,
        PlayersCantGainLife = 132,
        AuraSacrificeForIndestructible = 133,
        CantBlockUnlessControllerPays = 134,
        /// Creatures with greater power than this object can't block it.
        CantBeBlockedByGreaterPower = 174,
        OpponentsMustChooseFlagbearer = 135,
        CantAttackSourceController = 136,
        CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent = 137,
        AssignCombatDamageUsingToughness = 138,
        AttacksAttachedControllerEachCombatIfAble = 139,
        EnchantedCreatureWouldDieReturnToHand = 140,
        ControllerCreatureSpellsCantBeCountered = 142,
        NonmanaActivationCostReduction = 143,
        ProtectionFromInstants = 144,
        OwnTurnLimitedGraveyardPermanentCast = 145,
        // Provisional until the next coordinated catalog/IR release.
        DoubleDamageFromControlledOddManaSources = 146,
        SpellCostReductionForChosenCardType = 147,
        /// Generic reduction per color of a spell its caster chose for
        /// the source as it entered. One positive per-color amount.
        SpellCostReductionPerChosenColor = 217,
        /// Generic reduction per card sharing a name with the spell in its
        /// caster's graveyard. The operand is a positive per-card amount.
        SpellCostReductionPerGraveyardName = 251,
        SpellCostReductionForCharacteristics = 148,
        SpellCostReductionForSubtype = 149,
        SpellCostReductionForEitherSubtype = 150,
        SpellCostIncreaseForTypes = 151,
        /// Additional payment power for Crew and Saddle respectively.
        TapPowerBonus = 152,
        /// Affected players and maximum number of spells cast by each this turn.
        SpellLimitPerTurn = 153,
        /// A single reduction for a spell whose caster controls this subtype.
        SelfSpellCostReductionIfControlsSubtype = 154,
        /// A spell's own reduction while its ability's condition holds.
        SelfSpellCostReductionIfCondition = 155,
        /// A spell's own reduction when an announced target qualifies.
        SelfSpellCostReductionIfTargetMatches = 156,
        /// A spell's own increase when an announced target qualifies.
        SelfSpellCostIncreaseIfTargetMatches = 249,
        /// The ability holds a typed rule about how often abilities trigger
        /// (rules 603.2 and 603.2d).
        TriggerRule = 157,
        /// The spell can be cast only while the ability's condition program
        /// accepts the player who casts it (rules 601.3 and 601.3a).
        CastOnlyIf = 158,
        /// The ability's condition program is read for the caster as the
        /// casting is completed, and the spell keeps the answer (rule 601.2i).
        HeldAsCast = 208,
        /// A spell's own reduction: the printed generic amount times the count
        /// that its ability's condition program leaves in the named register.
        SelfSpellCostReductionByCount = 159,
        /// The same reduction, for a flashback cast only: "This spell costs
        /// {X} less to cast this way" (rules 601.2f and 702.34a).
        SelfSpellCostReductionByCountOfFlashback = 200,
        /// The spell can be cast as though it had flash while the ability's
        /// condition program accepts its caster (rules 601.3b and 702.8a).
        FlashIfCondition = 165,
        /// The ability's event body runs in place of its controller losing the
        /// game (rule 614.1a).
        ReplaceGameLossWithBody = 161,
        /// The ability's event body runs in place of a keyword action of a
        /// creature of its controller (rule 614.1a).
        ReplaceKeywordActionWithBody = 195,
        /// The object is goaded by the source's controller (rule 701.15).
        Goaded = 171,
        /// The object blocks each combat if able (rule 509.1c).
        BlocksEachCombatIfAble = 172,
        CantAttackSourceControllerOrPlaneswalkers = 173,
        /// The object can't attack its owner (rule 508.1c).
        CantAttackOwner = 190,
        /// The object can't attack its owner or a planeswalker that its owner
        /// controls (rule 508.1c).
        CantAttackOwnerOrPlaneswalkers = 201,
        /// The object can't attack a player that it was declared to attack
        /// this turn (rules 508.1c and 508.3e).
        CantAttackPlayerItAttacked = 191,
        /// The spell cost adjustment before this restriction applies once for
        /// each one that the ability's condition program counts into the
        /// named register (rule 601.2f).
        SpellCostAdjustmentByCount = 204,
        /// The spell cost reduction before this restriction also removes
        /// colored mana. The operands are the units of white, blue, black,
        /// red and green, and whether a unit that the cost cannot take
        /// reduces generic mana. They are part of the reduction's amount
        /// (rules 118.7b and 118.7c).
        SpellCostAdjustmentColored = 220,
        /// The source's controller has shroud (rule 702.18a).
        ControllerHasShroud = 221,
        /// The controller of the source has protection (rule 702.16).
        ControllerHasProtection = 179,
        LoyaltyCostAdjustment = 180,
        /// Players do not lose unspent mana as steps and phases end. The
        /// operands are whether every player is named and the set of mana
        /// types (rule 500.5).
        KeepsUnspentMana = 222,
        /// Unspent mana that players would lose becomes one type. The
        /// operands are whether every player is named and that type (rule
        /// 106.4).
        UnspentManaBecomes = 223,
        /// Tap another player's permanent for mana (rules 106.12 and 602.2).
        /// The operands name the permanent type and the allowed payments.
        TapOthersForMana = 228,
        /// The cost adjustment before this restriction is no adjustment: it
        /// names the spells that an alternative cost of the source's
        /// controller is for (rules 118.9 and 118.9a). The operands are the
        /// generic, white, blue, black, red, green and colorless mana of that
        /// cost, the zone that the spell must be cast from (any, hand or
        /// exile), whether it applies once each turn and whether only during
        /// that player's turn.
        SpellCostOffer = 224,
        /// The source's controller may pay {0} rather than a keyword cost of
        /// an ability that they activate (rules 118.9 and 602.2b). The
        /// operands are the class of the ability and which activations of
        /// each turn the offer is for: each one or the first.
        KeywordCostOffer = 225,
        /// What the spell or land that a play permission allows gets (rules
        /// 400.7a and 611.2). It follows the rows of that permission. The
        /// operands are the form of the gift and its value: a granted
        /// ability for as long as the permanent exists, or a keyword until
        /// end of turn.
        PlayRider = 226,
        /// The attacking player declares the blocks of each combat (rules
        /// 101.1 and 509.1a). No operands.
        AttackingPlayerChoosesBlocks = 227,
        /// Only the nearest opponent in the chosen direction and their planeswalkers.
        AttackInChosenDirection = 219,
        /// The card that has this ability has a casting ability that a rule
        /// or an effect gives to cards (rule 113.6). The operands are its form
        /// and the count of cards that an escape cost exiles.
        CastingAbility = 193,
        /// No card in a graveyard can be the target of a spell or an ability
        /// (rule 115.4).
        GraveyardCardsCantBeTargeted = 194,
        /// The cost adjustment before this restriction prices activated
        /// abilities: its predicate reads the object whose ability it is, and
        /// its payer is the player who activates it. The operands are that
        /// object's controller, the class of ability and the least total mana
        /// (rules 602.2b and 601.2f).
        ActivationCostAdjustment = 205,
        /// The object attacks the source's controller only if its controller
        /// pays this much generic mana (rules 508.1h-j).
        CantAttackSourceControllerUnlessPaid = 197,
        /// The same for that player and their planeswalkers.
        CantAttackSourceControllerOrPlaneswalkersUnlessPaid = 198,
        /// The same for their planeswalkers only.
        CantAttackSourceControllersPlaneswalkersUnlessPaid = 199,
        /// The selected object blocks a creature of the source's controller
        /// only if its controller pays for it (rules 509.1d-f). The operands
        /// state the amount and the tag of its [`crate::CombatCostUnit`].
        CantBlockSourceControllersCreaturesUnlessPaid = 182,
        /// Another short body happens in place of a described player's draw
        /// (rules 121.6 and 614.11). The operands state a [`crate::DrawRule`].
        ReplaceDraw = 235,
        /// The object is put into its owner's library instead of dying (rules
        /// 614.1a and 614.6). The operand says whether it goes on the bottom.
        DyingSourceToLibrary = 236,
        /// The controller rolls one die more and ignores the lowest roll
        /// (rules 614.1a and 706.6).
        RollExtraDieIgnoreLowest = 237,
        /// Another player's life gain is replaced (rule 614.1a). The first
        /// operand says whether each player is affected and not only the
        /// opponents, the second whether that much life is lost.
        ReplaceLifeGain = 238,
        /// A selected permanent that is tapped for mana produces the operand
        /// times as much of it (rules 106.12b and 614.1a).
        ManaMultiplier = 239,
        /// The controller may look at the face-down cards exiled with the
        /// source. Rule 406.3 lets that player go on looking.
        LookAtExiledWithSource = 240,
        /// The controller may look at face-down creatures that other players
        /// control: the operand is 1 for every other player and 2 for
        /// opponents.
        LookAtFaceDownCreatures = 241,
        /// A spending permission for the abilities of the source alone
        /// (rule 609.4b).
        ManaSpendForOwnAbilities = 242,
        /// A life gain of the controller is that many times as large.
        MultiplyLifeGain = 243,
        /// This card is revealed and shuffled into its owner's library instead
        /// of being put into a graveyard from anywhere (rules 614.1a, 614.6,
        /// and 701.20a).
        SourceToLibraryShuffled = 244,
        /// This permanent is exiled instead of leaving the battlefield to any
        /// other zone (rules 614.1a and 614.6).
        SourceLeavesBattlefieldExile = 245,
        /// This object's counters follow it except into a hand or library (122.2).
        CountersFollowBetweenZones = 218,
        /// The named players can't draw more than this many cards each turn
        /// (rules 101.2 and 121.1).
        DrawLimitPerTurn = 246,
        /// Another creature of the controller loses its +1/+1 counters and its
        /// damage instead of being destroyed.
        CountersReplaceDestruction = 196,
        /// The source is regenerated when it would be destroyed.
        RegeneratesWhenDestroyed = 247,
        /// The named players skip each extra turn that they would begin
        /// (rules 500.11 and 614.10).
        SkipExtraTurns = 248,
        /// Each player may play this many more lands in each of their turns
        /// (rule 305.2).
        EachPlayerAdditionalLandPlays = 181,
        /// A card that a spell or ability of an opponent makes its owner
        /// discard enters the battlefield instead of going to the graveyard
        /// (rules 614.1a and 614.6). The operands are the number and the kind
        /// of the counters that it enters with.
        OpponentDiscardToBattlefield = 189,
        /// The owner may reveal the card from the opening hand, which creates
        /// its delayed trigger (rules 103.6b and 603.7g). The operand is one
        /// if a trigger of its own waits for each opponent.
        RevealFromOpeningHand = 192,
        /// A commander that the controller designated costs {1} less for each
        /// time it was cast from the command zone this game.
        CommanderSpellCostReductionPerCast = 252,
        /// The controller of the source assigns the combat damage of each
        /// creature that attacks them (rules 510.1c and 802.4).
        DefenderAssignsAttackersDamage = 253,
    }
}

impl RestrictionKind {
    #[must_use]
    pub const fn inputs(self) -> &'static [ValueType] {
        match self {
            Self::NonmanaActivationCostReduction
            | Self::IncreaseLifeGain
            | Self::MultiplyLifeGain
            | Self::Dredge
            | Self::RevealFromOpeningHand
            | Self::AllowControllerIgnoreAttachedRestrictions
            | Self::OpponentsCantCastSpellsWithManaValueAtMost
            | Self::OwnTurnLimitedGraveyardPermanentCast
            | Self::AdditionalBlockCapacity
            | Self::AdditionalLandPlays
            | Self::EachPlayerAdditionalLandPlays
            | Self::AdditionalVote
            | Self::ControllerDevotionBonus
            | Self::CantAttackUnlessDefenderControlsBasicLand
            | Self::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast
            | Self::CantBlockAttackerPowerAtLeast
            | Self::CantAttackUnlessOtherCreaturesAttack
            | Self::CantBlockUnlessOtherCreaturesBlock
            | Self::DoesNotUntapCreaturePowerAtLeast
            | Self::CounterBackedSelfPrevention
            | Self::CantBeBlockedByPermanentTypes
            | Self::CantBeBlockedByColors
            | Self::CantBeBlockedByKeyword
            | Self::CantCastSpellsOrPlayLandsFromOriginalExpansion
            | Self::ReplaceDrawWithRevealDeniableForLife
            | Self::DamageSourceColorOverride
            | Self::ReplaceUntapWithCounterRemoval
            | Self::LandManaProduction
            | Self::LandTapManaUnit
            | Self::ManaMultiplier
            | Self::CantCastSpellsWithPermanentType
            | Self::Teamwork
            | Self::CollectEvidenceAlternativeCost
            | Self::SpellCostReduction
            | Self::InstantSorcerySpellCostReduction
            | Self::SelfSpellCostReductionIfBargained
            | Self::SelfSpellCostReductionIfControllerAttacked
            | Self::SelfSpellCostReductionIfTargetsTappedCreature
            | Self::SelfSpellCostReductionIfCondition
            | Self::SelfSpellCostReductionIfTargetMatches
            | Self::SelfSpellCostIncreaseIfTargetMatches
            | Self::SpellCostAdjustmentByCount
            | Self::SpellCostReductionForChosenCardType
            | Self::SpellCostReductionPerChosenColor
            | Self::SpellCostReductionPerGraveyardName
            | Self::SpellCostReductionWhenTargetingSource
            | Self::MorphCostIncrease
            | Self::AffinityForPermanentType
            | Self::OptionalSkipDrawStepGainLife
            | Self::DoesNotUntapIfAttackedDuringControllersLastTurn
            | Self::CantBlockUnlessControllerPays
            | Self::CantAttackUnlessControllerPays
            | Self::CantAttackSourceControllerUnlessPaid
            | Self::CantAttackSourceControllerOrPlaneswalkersUnlessPaid
            | Self::CantAttackSourceControllersPlaneswalkersUnlessPaid
            | Self::CantBeBlockedByBlockerPowerAtLeast
            | Self::CantBeBlockedByBlockerPowerAtMost
            | Self::OpponentsPermanentTypesEnterTapped
            | Self::PermanentTypesEnterTapped
            | Self::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand
            | Self::DyingSourceToLibrary
            | Self::LookAtFaceDownCreatures
            | Self::SpellCostChangeLife
            | Self::SpellPaidOnlyWith
            | Self::SkipExtraTurns => &[ValueType::Int],
            Self::ReplaceLifeGain | Self::KeepsUnspentMana | Self::UnspentManaBecomes | Self::Companion
            | Self::TapOthersForMana
            | Self::PlayLibraryTopTypes
            | Self::TapPowerBonus
            | Self::SpellLimitPerTurn
            | Self::DrawLimitPerTurn
            | Self::OpponentDiscardToBattlefield
            | Self::KeywordCostOffer
            | Self::PlayRider
            | Self::ReplaceKeywordActionWithBody => &[ValueType::Int, ValueType::Int],
            Self::CantBlockAttackerPowerAtLeastUnlessPaid
            | Self::CantBlockSourceControllersCreaturesUnlessPaid
            | Self::CantBlockAttackerColorPowerAtLeast
            | Self::MaximumHandSize
            | Self::ManaSpendAs
            | Self::ManaSpendForOwnAbilities
            | Self::ManaSpendAsAny
            | Self::SpellCostIncrease
            | Self::DoesNotUntapPermanentTypeAndColor
            | Self::DoesNotUntapPermanentTypeAndBasicLandType
            | Self::DoesNotUntapCreatureWithoutKeyword
            | Self::DoesNotUntapPermanentTypeAndKeyword
            | Self::SelfSpellCostReductionByCount
            | Self::SelfSpellCostReductionByCountOfFlashback
            | Self::CantBeTargetedByPermanentTypes
            | Self::CantBeTargetedByColor
            | Self::BlockableOnlyByPermanentTypesOrColor
            | Self::CantAttackUnlessControllerSacrificesBasicLands
            | Self::CastingAbility => {
                &[ValueType::Int, ValueType::Int]
            }
            Self::SpellCostOffer => &[ValueType::Int; 10],
            Self::SpellCostAdjustmentColored | Self::ActivatedAbilityCostModification => &[
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
            Self::LandwalkSubtype
            | Self::SnowLandwalkSubtype
            | Self::AffinityForSubtype
            | Self::CastLibraryTopSubtype => &[ValueType::Subtype],
            Self::SpellCostReductionForSubtype | Self::SelfSpellCostReductionIfControlsSubtype => {
                &[ValueType::Subtype, ValueType::Int]
            }
            Self::SpellCostReductionForEitherSubtype => {
                &[ValueType::Subtype, ValueType::Subtype, ValueType::Int]
            }
            Self::AuraAttachment => &[ValueType::Bool, ValueType::Bool],
            Self::DamageInterception
            | Self::CardTypeDamageInterception
            | Self::UntapMaximumOf => &[
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
            Self::SubtypeDamageInterception => &[
                ValueType::Int,
                ValueType::Subtype,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
            Self::TargetedActivatedAbilityCostModification => &[
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
            Self::ActivationCostAdjustment
            | Self::LoyaltyCostAdjustment
            | Self::SelfSpellCostReductionIfOpponentCounters
            | Self::SpellCostReductionForCharacteristics
            | Self::SpellCostIncreaseForTypes
            | Self::SpellColoredCostIncrease
            | Self::UntapMaximum
            | Self::ActivatedAbilityCostIncrease => {
                &[ValueType::Int, ValueType::Int, ValueType::Int]
            }
            Self::MayAssignCombatDamageAsUnblocked
            | Self::AttackingPlayerChoosesBlocks
            | Self::AttackInChosenDirection
            | Self::DefenderAssignsAttackersDamage
            | Self::AttacksEachCombatIfAble
            | Self::AssignCombatDamageUsingToughness
            | Self::LethalDamageUsesPower
            | Self::AttacksAttachedControllerEachCombatIfAble
            | Self::CantBeBlocked
            | Self::CantBeBlockedByLowerPower
            | Self::CantBeBlockedByGreaterPower
            | Self::CantBeBlockedExceptByThreeOrMore
            | Self::BlockedOnlyByAll
            | Self::CantBeBlockedByMoreThanOne
            | Self::CantBeBlockedByWalls
            | Self::DoesNotUntapSource
            | Self::DoesNotUntapAttachedObject
            | Self::PlayersSkipUntapSteps
            | Self::OptionalSkipTurnWhileTapped
            | Self::OptionalSkipDrawDuringDrawStep
            | Self::RevealFirstDrawEachTurn
            | Self::RevealFirstDrawOnOwnTurns
            | Self::MayRevealFirstDrawEachTurn
            | Self::DiscardMayTopdeck
            | Self::ControllerDamageKeepsLife
            | Self::ControllerGainsLifeFromRadiation
            | Self::ControllerHasHexproof
            | Self::PlayersHaveHexproof
            | Self::ControllerIgnoresOpponentsHexproof
            | Self::ControllerIgnoresOpponentsCreatureHexproof
            | Self::ControllerHasShroud
            | Self::ControllerHasProtection
            | Self::GraveyardCardsCantBeTargeted
            | Self::CantLoseForLifeTotal
            | Self::ControllerPlaneswalkersKeepZeroLoyalty
            | Self::ReplaceGameLossWithBody
            | Self::PlayersCantGainLife
            | Self::OpponentsMustChooseFlagbearer
            | Self::TriggerRule
            | Self::CastOnlyIf
            | Self::HeldAsCast
            | Self::FlashIfCondition
            | Self::CantAttackSourceController
            | Self::CantAttackSourceControllerOrPlaneswalkers
            | Self::CantAttackOwner
            | Self::CantAttackOwnerOrPlaneswalkers
            | Self::CantAttackPlayerItAttacked
            | Self::ReplaceLifeGainWithDraw
            | Self::BlockableOnlyByWalls
            | Self::MustBeBlockedIfAble
            | Self::Goaded
            | Self::BlocksEachCombatIfAble
            | Self::MustBeBlockedByAllAble
            | Self::CanAttackAsThoughNoDefender
            | Self::CanAttackAsThoughHaste
            | Self::CanAttackAsThoughHasteUnlessEnteredThisTurn
            | Self::RedirectUnblockedCombatDamageToSource
            | Self::UnlimitedLandPlays
            | Self::PlayLandsFromGraveyard
            | Self::MayChooseNotToUntapSource
            | Self::RevealLibraryTop
            | Self::LookAtLibraryTop
            | Self::LookAtExiledWithSource
            | Self::SourceToLibraryShuffled
            | Self::SourceLeavesBattlefieldExile
            | Self::CountersFollowBetweenZones
            | Self::RegeneratesWhenDestroyed
            | Self::CountersReplaceDestruction
            | Self::BeginGameOnBattlefield
            | Self::PlayWithHandRevealed
            | Self::ReplaceDrawWithRevealTopCreature
            | Self::PlayersPlayWithHandsRevealed
            | Self::OpponentsPlayWithHandsRevealed
            | Self::PlayersPlayWithTopCardsRevealed
            | Self::CantAttackUnlessControllerSacrificesLand
            | Self::ControllerChangeToOtherPlayer
            | Self::SpellSacrificeSwampPerBlackManaSymbol
            | Self::CommanderSpellCostReductionPerCast
            | Self::ActivatedAbilitySacrificeSwampPerBlackManaSymbol
            | Self::AttacksAlone
            | Self::PermanentsEnterTapped
            | Self::CantAttack
            | Self::CantAttackIfAttackedDuringControllersLastTurn
            | Self::PlayersCantPlayLands
            | Self::LandsCantEnterBattlefield
            | Self::LegendaryLandwalk
            | Self::NonbasicLandwalk
            | Self::SnowLandwalk
            | Self::CanBlockAnyNumber
            | Self::BlockCapacityPerEquipment
            | Self::MustBeBlockedByAllFlying
            | Self::SplitSecond
            | Self::FlashWithCleanupSacrifice
            | Self::SpellCantBeCountered
            | Self::CantPhaseIn
            | Self::CantPhaseOut
            | Self::ControllerCreatureSpellsCantBeCountered
            | Self::DoubleDamageFromControlledOddManaSources
            | Self::PlayersCantCastSpells
            | Self::OpponentsCantCastSpellsDuringControllersTurn
            | Self::CantBeTargetedBySpellsUnlessAttackedOrBlocked
            | Self::BlockableOnlyByWallsOrFlying
            | Self::ProtectionFromArtifacts
            | Self::ProtectionFromInstants
            | Self::CanBlockOnlyFlying
            | Self::CantActivateAbilities
            | Self::AffinityForTokens
            | Self::AuraSacrificeForIndestructible
            | Self::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent
            | Self::EnchantedCreatureWouldDieReturnToHand
            | Self::RollExtraDieIgnoreLowest
            // The number of operands depends on the body. The verifier checks it.
            | Self::ReplaceDraw => &[],
        }
    }

    #[must_use]
    pub const fn required_capability(self) -> Option<Capability> {
        self.required_capability_for()
    }

    #[must_use]
    pub const fn required_capability_for<A>(self) -> Option<CapabilityIr<A>> {
        match self {
            Self::SpellCostIncrease
            | Self::SpellColoredCostIncrease
            | Self::Teamwork
            | Self::CollectEvidenceAlternativeCost
            | Self::SpellCostReduction
            | Self::InstantSorcerySpellCostReduction
            | Self::AffinityForPermanentType
            | Self::AffinityForSubtype
            | Self::AffinityForTokens
            | Self::SelfSpellCostReductionByCount
            | Self::SelfSpellCostReductionByCountOfFlashback
            | Self::SpellCostAdjustmentByCount
            | Self::SpellCostAdjustmentColored
            | Self::SpellCostOffer
            | Self::KeywordCostOffer
            | Self::ActivationCostAdjustment
            | Self::LoyaltyCostAdjustment
            | Self::SelfSpellCostReductionIfBargained
            | Self::SelfSpellCostReductionIfControllerAttacked
            | Self::SelfSpellCostReductionIfTargetsTappedCreature
            | Self::SelfSpellCostReductionIfCondition
            | Self::SelfSpellCostReductionIfTargetMatches
            | Self::SelfSpellCostIncreaseIfTargetMatches
            | Self::SelfSpellCostReductionIfOpponentCounters
            | Self::SpellCostReductionForChosenCardType
            | Self::SpellCostReductionPerChosenColor
            | Self::SpellCostReductionPerGraveyardName
            | Self::SpellCostReductionForCharacteristics
            | Self::SpellCostIncreaseForTypes
            | Self::SpellCostReductionForSubtype
            | Self::SelfSpellCostReductionIfControlsSubtype
            | Self::SpellCostReductionForEitherSubtype
            | Self::SpellCostReductionWhenTargetingSource
            | Self::ActivatedAbilityCostIncrease
            | Self::ActivatedAbilityCostModification
            | Self::NonmanaActivationCostReduction
            | Self::MorphCostIncrease
            | Self::SpellSacrificeSwampPerBlackManaSymbol
            | Self::CommanderSpellCostReductionPerCast
            | Self::ActivatedAbilitySacrificeSwampPerBlackManaSymbol => {
                Some(CapabilityIr::CostCalculation)
            }
            _ => None,
        }
    }
}
