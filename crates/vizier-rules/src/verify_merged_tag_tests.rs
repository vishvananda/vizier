use crate::{ActionKind, ProposalKind, QueryKind, RestrictionKind};

#[path = "verify_artifact_group_contract.rs"]
mod artifact_group;
#[path = "verify_attached_restriction_tags.rs"]
mod attached_restrictions;
#[path = "verify_cloak_tags.rs"]
mod cloak;

#[test]
fn merged_action_and_restriction_tags_remain_stable() {
    let program = crate::mutate_resolution_program();
    crate::verify(&program, &crate::NativeRegistry::default())
        .expect("typed mutate resolution contract");
    cloak::assert_stable_tags();
    query_and_proposal_tags_remain_stable();
    assert_eq!(ActionKind::ManageLinkedExile.tag(), 113);
    assert_eq!(ActionKind::RandomHandProcedure.tag(), 114);
    assert_eq!(ActionKind::AddValidatedResource.tag(), 117);
    assert_eq!(ActionKind::SpecialDamagePrevention.tag(), 118);
    assert_eq!(ActionKind::RepeatCoinFlipDamage.tag(), 119);
    assert_eq!(ActionKind::DestructionPayment.tag(), 120);
    assert_eq!(ActionKind::ObjectSetZoneChange.tag(), 121);
    assert_eq!(
        ActionKind::AnyPlayerMaySacrificePermanentsOrTakeDamage.tag(),
        122
    );
    assert_eq!(ActionKind::IncreaseSpeed.tag(), 150);
    assert_eq!(ActionKind::from_tag(150), Some(ActionKind::IncreaseSpeed));
    assert_eq!(ActionKind::InspectLibraryTop.tag(), 123);
    assert_eq!(ActionKind::EachPlayerResourceSequence.tag(), 124);
    assert_eq!(ActionKind::CoinFlipTargetSacrifice.tag(), 125);
    assert_eq!(
        ActionKind::from_tag(182),
        Some(ActionKind::VentureIntoDungeon)
    );
    assert_eq!(ActionKind::from_tag(183), None);
    assert_eq!(ActionKind::from_tag(264), Some(ActionKind::ExileTopForPlay));
    assert_eq!(
        ActionKind::from_tag(266),
        Some(ActionKind::ChooseInspectedLibraryTopPlacement)
    );
    assert_eq!(
        ActionKind::from_tag(267),
        Some(ActionKind::TransferChosenCounters)
    );
    assert_eq!(ActionKind::DuplicateDepartedCounters.tag(), 268);
    assert_eq!(
        ActionKind::from_tag(268),
        Some(ActionKind::DuplicateDepartedCounters)
    );
    assert_eq!(ActionKind::PublicLibraryPileChoice.tag(), 269);
    assert_eq!(
        ActionKind::from_tag(269),
        Some(ActionKind::PublicLibraryPileChoice)
    );
    assert_eq!(ActionKind::EmblemCreation.tag(), 270);
    assert_eq!(ActionKind::from_tag(270), Some(ActionKind::EmblemCreation));
    assert_eq!(ActionKind::RepeatProcessCapped.tag(), 966);
    assert_eq!(ActionKind::ProcessStart.tag(), 967);
    for (tag, action) in [
        (271, ActionKind::ApplySourcePowerDamageToTarget),
        (272, ActionKind::ApplyObjectPowerDamageToSelf),
        (273, ActionKind::AdjustExistingCounters),
        (274, ActionKind::DistributeCountersAtResolution),
        (275, ActionKind::BoundedPlayerDraws),
        (276, ActionKind::SimultaneousSacrifice),
        (277, ActionKind::RequireSourceAttackAtRandomOpponent),
        (278, ActionKind::InspectedLibraryCardToHand),
        (279, ActionKind::ExchangeLifeTotals),
        (282, ActionKind::SampleUncalledCoinsPerObject),
        (285, ActionKind::PlaceRandomMissingCounter),
        (286, ActionKind::PlaceTargetAtLibraryBottom),
        (287, ActionKind::MillUntilAndReanimate),
        (304, ActionKind::PlaceTargetInLibraryFromTop),
    ] {
        assert_eq!(action.tag(), tag);
        assert_eq!(ActionKind::from_tag(tag), Some(action));
    }
    assert_eq!(
        ActionKind::from_tag(184),
        Some(ActionKind::PayResourceOrLoseLife)
    );
    assert_eq!(ActionKind::from_tag(185), Some(ActionKind::RevealedDraw));
    assert_eq!(ActionKind::from_tag(186), Some(ActionKind::Exploit));
    assert_eq!(ActionKind::FlipObject.tag(), 187);
    assert_eq!(ActionKind::from_tag(187), Some(ActionKind::FlipObject));
    crate::attacking_copy_action_contract::assert_verifier_contract();
    assert_eq!(ActionKind::OfferAttackingCopiesForOtherOpponents.tag(), 188);
    assert_eq!(
        ActionKind::from_tag(188),
        Some(ActionKind::OfferAttackingCopiesForOtherOpponents)
    );
    assert_eq!(ActionKind::RegionCardSelection.tag(), 189);
    assert_eq!(
        ActionKind::from_tag(189),
        Some(ActionKind::RegionCardSelection)
    );
    assert_eq!(ActionKind::ReturnCraftedSource.tag(), 190);
    assert_eq!(
        ActionKind::from_tag(190),
        Some(ActionKind::ReturnCraftedSource)
    );
    assert_eq!(ActionKind::Bolster.tag(), 191);
    assert_eq!(ActionKind::from_tag(191), Some(ActionKind::Bolster));
    assert_eq!(ActionKind::PairObjects.tag(), 192);
    assert_eq!(ActionKind::from_tag(192), Some(ActionKind::PairObjects));
    assert_eq!(ActionKind::TokenCopyWithKeywordException.tag(), 193);
    assert_eq!(
        ActionKind::from_tag(193),
        Some(ActionKind::TokenCopyWithKeywordException)
    );
    // Learn chooses its Lesson with `Operation::ChooseOutsideCard`.
    assert_eq!(ActionKind::from_tag(194), None);
    assert_eq!(ActionKind::Devour.tag(), 195);
    assert_eq!(ActionKind::from_tag(195), Some(ActionKind::Devour));
    assert_eq!(ActionKind::Copy.tag(), 196);
    assert_eq!(ActionKind::from_tag(196), Some(ActionKind::Copy));
    assert_eq!(ActionKind::Renown.tag(), 197);
    assert_eq!(ActionKind::from_tag(197), Some(ActionKind::Renown));
    assert_eq!(ActionKind::JobSelect.tag(), 198);
    assert_eq!(ActionKind::from_tag(198), Some(ActionKind::JobSelect));
    assert_eq!(
        ActionKind::from_tag(199),
        Some(ActionKind::TokenCreationWithSourceAttachment)
    );
    assert_eq!(ActionKind::TokenCreationWithSourceAttachment.tag(), 199);
    assert_eq!(ActionKind::PlanarDeckCards.tag(), 1141);
    assert_eq!(
        ActionKind::from_tag(1141),
        Some(ActionKind::PlanarDeckCards)
    );
    assert_eq!(ActionKind::PlanarAction.tag(), 992);
    assert_eq!(ActionKind::from_tag(992), Some(ActionKind::PlanarAction));
    assert_eq!(ActionKind::RecordGivenGift.tag(), 993);
    assert_eq!(ActionKind::from_tag(993), Some(ActionKind::RecordGivenGift));
    assert_eq!(ActionKind::BecomeMonarch.tag(), 200);
    assert_eq!(ActionKind::from_tag(200), Some(ActionKind::BecomeMonarch));
    for (kind, tag) in [
        (ActionKind::SuspectObject, 201),
        (ActionKind::ReanimateSuspectedObject, 202),
        (ActionKind::RemoveSuspectedObject, 203),
    ] {
        assert_eq!(kind.tag(), tag);
        assert_eq!(ActionKind::from_tag(tag), Some(kind));
    }
    assert_eq!(ActionKind::from_tag(204), Some(ActionKind::MeldObjects));
    assert_eq!(ActionKind::DrainOpponentLife.tag(), 205);
    assert_eq!(
        ActionKind::from_tag(205),
        Some(ActionKind::DrainOpponentLife)
    );
    assert_eq!(ActionKind::DetachSource.tag(), 206);
    assert_eq!(ActionKind::from_tag(206), Some(ActionKind::DetachSource));
    assert_eq!(ActionKind::MiracleChoice.tag(), 207);
    assert_eq!(ActionKind::from_tag(207), Some(ActionKind::MiracleChoice));
    assert!(ActionKind::MiracleChoice.contract().inputs.is_empty());
    assert_eq!(ActionKind::RevealHandDiscardByChooser.tag(), 208);
    assert_eq!(
        ActionKind::from_tag(208),
        Some(ActionKind::RevealHandDiscardByChooser)
    );
    assert_eq!(ActionKind::RoomDoorChange.tag(), 209);
    assert_eq!(ActionKind::from_tag(209), Some(ActionKind::RoomDoorChange));
    assert_eq!(ActionKind::GrantEntryKeyword.tag(), 210);
    assert_eq!(
        ActionKind::from_tag(210),
        Some(ActionKind::GrantEntryKeyword)
    );
    assert_eq!(ActionKind::GrantEntryAbility.tag(), 998);
    assert_eq!(
        ActionKind::from_tag(998),
        Some(ActionKind::GrantEntryAbility)
    );
    assert_eq!(ActionKind::GiveAnotherOfEachCounter.tag(), 999);
    assert_eq!(
        ActionKind::from_tag(999),
        Some(ActionKind::GiveAnotherOfEachCounter)
    );
    assert_eq!(ActionKind::CardCopyCast.tag(), 211);
    assert_eq!(ActionKind::from_tag(211), Some(ActionKind::CardCopyCast));
    assert_eq!(ActionKind::Awaken.tag(), 212);
    assert_eq!(ActionKind::from_tag(212), Some(ActionKind::Awaken));
    assert_eq!(ActionKind::EnergyCast.tag(), 213);
    assert_eq!(ActionKind::from_tag(213), Some(ActionKind::EnergyCast));
    assert_eq!(ActionKind::CipherEncode.tag(), 214);
    assert_eq!(ActionKind::from_tag(214), Some(ActionKind::CipherEncode));
    assert_eq!(ActionKind::CipherCastCopy.tag(), 215);
    assert_eq!(ActionKind::from_tag(215), Some(ActionKind::CipherCastCopy));
    assert_eq!(ActionKind::Embalm.tag(), 216);
    assert_eq!(ActionKind::from_tag(216), Some(ActionKind::Embalm));
    assert_eq!(ActionKind::Hideaway.tag(), 217);
    assert_eq!(ActionKind::from_tag(217), Some(ActionKind::Hideaway));
    for (tag, kind) in [
        (218, ActionKind::TakeExclusiveDesignation),
        (219, ActionKind::VentureIntoUndercity),
        (220, ActionKind::RevealCreatureWithCountersAndHexproof),
    ] {
        assert_eq!(kind.tag(), tag);
        assert_eq!(ActionKind::from_tag(tag), Some(kind));
    }
    backlog_action_and_restriction_tags_remain_stable();

    assert_eq!(
        RestrictionKind::OpponentsCantCastSpellsWithManaValueAtMost.tag(),
        109
    );
    // The three closed cost counts are retired. A rule for revealed library
    // tops has the first of their tags; the others stay unused.
    assert_eq!(
        RestrictionKind::from_tag(115),
        Some(RestrictionKind::PlayersPlayWithTopCardsRevealed)
    );
    assert_eq!(RestrictionKind::from_tag(123), None);
    assert_eq!(RestrictionKind::SelfSpellCostReductionByCount.tag(), 159);
    assert_eq!(
        RestrictionKind::SelfSpellCostReductionByCountOfFlashback.tag(),
        200
    );
    assert_eq!(ActionKind::CombatTargetPaymentChoice.tag(), 92);
    assert_eq!(ActionKind::from_tag(260), None);
    assert_eq!(ActionKind::from_tag(25), None);
    assert_eq!(ActionKind::BindReanimatedAura.tag(), 263);
    assert_eq!(
        ActionKind::from_tag(263),
        Some(ActionKind::BindReanimatedAura)
    );
    assert_eq!(ActionKind::from_tag(262), None);
    assert_eq!(ActionKind::MoveHandsToLibraries.tag(), 21);
    assert_eq!(ActionKind::from_tag(261), None);
    assert_eq!(
        RestrictionKind::CantBlockAttackerColorPowerAtLeast.tag(),
        71
    );
    assert_eq!(RestrictionKind::Teamwork.tag(), 111);
    assert_eq!(
        RestrictionKind::from_tag(111),
        Some(RestrictionKind::Teamwork)
    );
}

/// Tags appended by the 2026-10-21 backlog integration, in packet order.
fn backlog_action_and_restriction_tags_remain_stable() {
    crate::licid_action_contract::assert_verifier_contract();
    for (kind, tag) in [
        (ActionKind::Airbend, 221),
        (ActionKind::TransferCounters, 222),
        (ActionKind::Phasing, 223),
        (ActionKind::SolveCase, 224),
        (ActionKind::Specialize, 1040),
        (ActionKind::OpenAttraction, 1041),
        (ActionKind::AttackingTokenBatchWithDelayedSacrifice, 225),
        (ActionKind::Riot, 226),
        (ActionKind::Champion, 227),
        (ActionKind::RequireAttackAtPlayer, 228),
        (ActionKind::InstantiateCopy, 229),
        (ActionKind::ReversibleAuraForm, 230),
        (ActionKind::Tribute, 231),
        (ActionKind::Haunt, 233),
        (ActionKind::Recruit, 234),
        (ActionKind::ObjectSelection, 236),
        (ActionKind::BatchSacrifice, 237),
        (ActionKind::CreationBatchWithDelayedEffect, 244),
        (ActionKind::ShieldObjectFromChosenSource, 245),
    ] {
        assert_eq!(kind.tag(), tag);
        assert_eq!(ActionKind::from_tag(tag), Some(kind));
    }
    assert_eq!(ActionKind::ConductVote.tag(), 232);
    assert_eq!(ActionKind::from_tag(232), Some(ActionKind::ConductVote));
    assert_eq!(ActionKind::Amplify.tag(), 235);
    assert_eq!(ActionKind::from_tag(235), Some(ActionKind::Amplify));
    assert_eq!(ActionKind::InitializeDayAsEnters.tag(), 241);
    assert_eq!(
        ActionKind::from_tag(241),
        Some(ActionKind::InitializeDayAsEnters)
    );
    assert_eq!(ActionKind::ReflexiveAttachedCreation.tag(), 242);
    assert_eq!(
        ActionKind::from_tag(242),
        Some(ActionKind::ReflexiveAttachedCreation)
    );
    assert_eq!(ActionKind::CasualtyLoyaltyCopy.tag(), 243);
    assert_eq!(
        ActionKind::from_tag(243),
        Some(ActionKind::CasualtyLoyaltyCopy)
    );

    assert_eq!(ActionKind::ShieldObjectFromChosenSource.tag(), 245);
    assert_eq!(
        ActionKind::from_tag(245),
        Some(ActionKind::ShieldObjectFromChosenSource)
    );

    for (kind, tag) in [
        (ActionKind::PreventChosenSourceDamageToTarget, 246),
        (ActionKind::RedirectAttachedDamageToTarget, 247),
        (ActionKind::DetachAttachedObject, 252),
        (ActionKind::TargetHandOptionalNonlandDiscardByChooser, 253),
    ] {
        assert_eq!(kind.tag(), tag);
        assert_eq!(ActionKind::from_tag(tag), Some(kind));
    }
    assert_eq!(ActionKind::CreateTokenWithAttachmentCounters.tag(), 254);
    assert_eq!(
        ActionKind::from_tag(254),
        Some(ActionKind::CreateTokenWithAttachmentCounters)
    );
    assert_eq!(ActionKind::RemoveAllCountersFromObject.tag(), 248);
    assert_eq!(
        ActionKind::from_tag(248),
        Some(ActionKind::RemoveAllCountersFromObject)
    );
    for (kind, tag, inputs) in [
        (
            ActionKind::AttachmentContinuousEffect,
            249,
            &[crate::ValueType::Ability, crate::ValueType::Duration][..],
        ),
        (
            ActionKind::AttachmentTapState,
            250,
            &[crate::ValueType::Bool][..],
        ),
    ] {
        assert_eq!(kind.tag(), tag);
        assert_eq!(ActionKind::from_tag(tag), Some(kind));
        assert_eq!(kind.contract().inputs, inputs);
    }
    artifact_group::assert_contract();
    assert_eq!(
        ActionKind::from_tag(255),
        Some(ActionKind::GraveyardAttachmentChoice)
    );
    assert_eq!(
        ActionKind::from_tag(256),
        Some(ActionKind::ReanimateTargetOnSourceHost)
    );
    assert_eq!(ActionKind::from_tag(257), Some(ActionKind::AuraReturn));
    assert_eq!(ActionKind::from_tag(131), None);
    assert_eq!(ActionKind::from_tag(258), None);
    assert_eq!(
        crate::CapturedRuleKind::from_tag(16),
        Some(crate::CapturedRuleKind::CantRegenerate)
    );
    assert_eq!(crate::CapturedRuleKind::CastSpellsAsThoughFlash.tag(), 17);
    assert_eq!(
        crate::CapturedRuleKind::from_tag(17),
        Some(crate::CapturedRuleKind::CastSpellsAsThoughFlash)
    );
    assert_eq!(
        crate::CapturedRuleKind::from_tag(18),
        Some(crate::CapturedRuleKind::PlayerLifeTotalLocked)
    );
    assert_eq!(
        crate::CapturedRuleKind::from_tag(19),
        Some(crate::CapturedRuleKind::PlayerProtectionFromEverything)
    );
    assert_eq!(
        crate::CapturedRuleKind::from_tag(20),
        Some(crate::CapturedRuleKind::MustBeBlockedIfAble)
    );
    assert_eq!(
        crate::CapturedRuleKind::from_tag(21),
        Some(crate::CapturedRuleKind::MustBeBlockedByAllAble)
    );
    assert_eq!(
        crate::CapturedRuleKind::from_tag(22),
        Some(crate::CapturedRuleKind::BlockIfAble)
    );
    assert_eq!(crate::CapturedRuleKind::from_tag(23), None);
    assert_eq!(ActionKind::from_tag(259), None);
    assert_eq!(ActionKind::from_tag(u16::MAX), None);

    assert_eq!(ActionKind::from_tag(u16::MAX), None);
    assert_eq!(ActionKind::from_tag(0), None);
    for (kind, tag) in [
        (RestrictionKind::Dredge, 116),
        (RestrictionKind::PlayLibraryTopTypes, 117),
        (RestrictionKind::RevealLibraryTop, 118),
        (RestrictionKind::Companion, 120),
        (RestrictionKind::ControllerHasHexproof, 121),
        (RestrictionKind::PlayersHaveHexproof, 162),
        (RestrictionKind::CantBeBlockedByLowerPower, 122),
        (RestrictionKind::PlayLandsFromGraveyard, 128),
        (RestrictionKind::IncreaseLifeGain, 130),
        (RestrictionKind::MultiplyLifeGain, 243),
    ] {
        assert_eq!(kind.tag(), tag);
        assert_eq!(RestrictionKind::from_tag(tag), Some(kind));
    }
    attached_restrictions::assert_contract();
}

fn query_and_proposal_tags_remain_stable() {
    use crate::CreatureDeathFilter as Filter;
    let queries = [
        (QueryKind::Permission, 1),
        (QueryKind::Restrictions, 2),
        (QueryKind::Cost, 3),
        (QueryKind::TargetLegal, 4),
        (QueryKind::Controller, 5),
        (QueryKind::Characteristics, 6),
        (QueryKind::Visibility, 7),
        (QueryKind::Terminal, 8),
        (QueryKind::ProposalAffectedIsSource, 9),
        (QueryKind::ProposalDamageAmount, 10),
        (QueryKind::Owner, 11),
        (QueryKind::ObjectManaValue, 12),
        (QueryKind::ObjectToughness, 13),
        (QueryKind::PlayerHandSize, 14),
        (QueryKind::ControlledBasicLandCount, 15),
        (QueryKind::ControlledSnowLandCount, 46),
        (QueryKind::PlayerDamageThisTurn, 16),
        (QueryKind::ObjectCounterCount, 17),
        (QueryKind::CreaturesDiedThisTurn, 18),
        (QueryKind::TargetController, 19),
        (QueryKind::TargetPower, 20),
        (QueryKind::ObjectChosenBasicLandType, 21),
        (QueryKind::ObjectCharacteristicCount, 22),
        (QueryKind::ObjectStoredInteger, 34),
        (QueryKind::ObjectEntryLifePaid, 44),
        (QueryKind::ObjectOwner, 23),
        (QueryKind::PlayerLifeTotal, 24),
        (QueryKind::AbilityActivationsThisTurn, 25),
        (QueryKind::ObjectAttackedThisTurn, 26),
        (QueryKind::ObjectBlockedOrWasBlockedSinceLastUpkeep, 41),
        (QueryKind::ActivePlayer, 27),
        (QueryKind::ObjectContinuouslyControlledBySinceTurnStart, 28),
        (QueryKind::TargetSetSize, 29),
        (QueryKind::ObjectsAboveSourceByCardTypeCount, 30),
        (QueryKind::ObjectInRegion, 31),
        (QueryKind::TargetManaValue, 32),
        (QueryKind::TargetHasColors, 40),
        (QueryKind::PlayerDamageByPermanentTypeThisTurn, 33),
        (QueryKind::CurrentObject, 35),
        (QueryKind::ObjectInformation, 183),
        (QueryKind::CounterableCount, 184),
        (QueryKind::ObjectSetSize, 36),
        (QueryKind::TargetMatchesCharacteristics, 37),
        (QueryKind::ObjectHasCardName, 38),
        (QueryKind::ObjectPower, 39),
        (QueryKind::ObjectOtherBattlefieldSubtypeCount, 42),
        (QueryKind::ObjectIsTapped, 43),
        (QueryKind::OpponentOfPlayer, 45),
        (QueryKind::ObjectIsSnow, 47),
        (QueryKind::PlayerControlsSnowSwamp, 48),
        (QueryKind::TargetToughness, 49),
        (QueryKind::ObjectDealtDamageToOpponentThisTurn, 50),
        (QueryKind::TargetHasKeyword, 51),
        (QueryKind::PlayersAreOpponents, 52),
        (QueryKind::TargetIsSnow, 53),
        (QueryKind::AnyPlayerLifeAtMost, 54),
        (QueryKind::SpellWasKicked, 55),
        (QueryKind::ControlledBasicLandTypeCount, 56),
        (QueryKind::PlayerAttackedThisTurn, 57),
        (QueryKind::PlayerSpeed, 58),
        (QueryKind::ControlledCreaturesWithCounterCount, 59),
        (QueryKind::SpellManaColorsSpent, 60),
        (QueryKind::ActivationManaColorsSpent, 254),
        (QueryKind::ActivationManaColorMask, 250),
        (QueryKind::ObjectSetColorMask, 252),
        (QueryKind::TargetObject, 61),
        (QueryKind::ControlledCreaturesPowerAtLeastCount, 62),
        (QueryKind::GiftWasPromised, 63),
        (QueryKind::GiftRecipient, 64),
        (QueryKind::ModeChooser, 143),
        (QueryKind::OpponentsDamageThisTurn, 65),
        (QueryKind::OpponentsCardsDrawnThisTurn, 123),
        (QueryKind::ControlledCreatureDistinctPowerCount, 66),
        (QueryKind::ObjectIsSuspected, 67),
        (QueryKind::SpellManaSpent, 68),
        (QueryKind::ControllerDevotion, 69),
        (QueryKind::ControlledPermanentCount, 70),
        (QueryKind::PlayerPermanentLeftBattlefieldThisTurn, 71),
        (QueryKind::MeldCandidates, 72),
        (QueryKind::SpellUsedTeamwork, 73),
        (QueryKind::SourceCanTransform, 74),
        (QueryKind::ObjectChosenColor, 75),
        (QueryKind::MatchingChosenColors, 246),
        (QueryKind::EmergeSacrificeToughness, 76),
        (QueryKind::ControlledPermanentColorCount, 77),
        (QueryKind::VoidCondition, 78),
        (QueryKind::PlayerControlsOwnCommander, 79),
        (QueryKind::PlayerGainedLifeThisTurn, 80),
        (QueryKind::LibraryTopSharesSourceCreatureType, 81),
        (QueryKind::PlayerOpponentsAttackedThisCombat, 82),
        (QueryKind::PlayerCelebration, 83),
        (QueryKind::ObjectOtherControlledSubtypeCount, 84),
        (QueryKind::SpellCastDuringOwnMainPhase, 85),
        (QueryKind::SpellProwlPaid, 86),
        (QueryKind::ObjectSetManaSymbols, 87),
        (QueryKind::ObjectIsSuspended, 88),
        (QueryKind::PlayerNonhandSpellsCastThisTurn, 89),
        (QueryKind::ObjectCastingManaColors, 90),
        (QueryKind::PlayerCardsDrawnThisTurn, 91),
        (QueryKind::OwnedCommandersOnBattlefieldOrCommand, 92),
        (QueryKind::ImmediateSuccessor, 93),
        (QueryKind::AttachedObject, 94),
        (QueryKind::AttachedObjects, 124),
        (QueryKind::SacrificeableObjects, 125),
        (QueryKind::ObjectReferenceCounterCount, 95),
        (QueryKind::ImmediateSuccessorInRegion, 96),
        (QueryKind::ResolvingSourceCounterCount, 97),
        (QueryKind::ObjectInSet, 98),
        (QueryKind::ObjectCouldAttackThisTurn, 99),
        (QueryKind::ObjectAcquiredByThisTurn, 100),
        (QueryKind::ObjectContinuouslyControlledSinceTimestamp, 101),
        (QueryKind::OpponentsAtLeast, 102),
        (QueryKind::ControlledPermanentThreshold, 103),
        (QueryKind::DepartedObjectHadCounters, 104),
        (QueryKind::PlayerHasCitysBlessing, 105),
        (QueryKind::RegionObjectCount, 106),
        (QueryKind::SamePlayer, 107),
        (QueryKind::OpponentCount, 108),
        (QueryKind::PlayerLifeGainedThisTurn, 109),
        (QueryKind::PlayerSpellsCastThisTurn, 110),
        (QueryKind::PlayerGraveyardCardTypeCount, 111),
        (QueryKind::PlayerPartySize, 112),
        (QueryKind::FilteredCreatureDeathsThisTurn, 113),
        (QueryKind::PlayerStartingLife, 114),
        (QueryKind::SpellCastTest, 115),
        (QueryKind::PlayerFact, 116),
        (QueryKind::TurnWindow, 117),
        (QueryKind::SpellTimesKicked, 118),
        (QueryKind::ConjureMark, 119),
        (QueryKind::ConjuredSince, 120),
        (QueryKind::IntensityAdded, 121),
        (QueryKind::SoleObject, 166),
        (QueryKind::CounterKindTag, 164),
        (QueryKind::DefendingPlayer, 178),
        (QueryKind::AttackedRecipient, 173),
        (QueryKind::PlayerAttacksPlayer, 179),
        (QueryKind::AttachedPlayer, 180),
        (QueryKind::RememberedPlayer, 249),
        (QueryKind::ChosenPlayer, 181),
        (QueryKind::ChosenObject, 148),
        (QueryKind::PlayerAttackedPlayerThisTurn, 182),
        (QueryKind::PlayerAttackedPlayerLastTurn, 130),
        (QueryKind::PlayerExtreme, 190),
        (QueryKind::PlayerGroupExtreme, 191),
        (QueryKind::PlayerCounterExtreme, 192),
        (QueryKind::ChosenAnchorWord, 193),
        (QueryKind::AbilityActionUntaken, 220),
        (QueryKind::ObjectDirectlyAboveSourceByCardTypeCount, 221),
        (QueryKind::AbilityResolutionsThisTurn, 196),
        (QueryKind::AnnouncedShare, 147),
        (QueryKind::PermanentCastingMana, 197),
        (QueryKind::PlayerSetSize, 137),
        (QueryKind::PlayerCopies, 138),
        (QueryKind::PlayerCount, 139),
        (QueryKind::DamageUntilLethal, 247),
        (QueryKind::SpellAnnouncedX, 248),
        (QueryKind::ObjectTimesKicked, 149),
        (QueryKind::SpellObjectTarget, 244),
        (QueryKind::DamageUntilLethalFromResolving, 241),
        (QueryKind::PlayerInSet, 253),
        (QueryKind::PlayerLifeMayBecome, 154),
        (QueryKind::StackCopiesOfCards, 251),
        (QueryKind::AttachableToHost, 198),
        (QueryKind::PlayerSeatedAfter, 160),
        (QueryKind::ObjectCastTest, 155),
        (QueryKind::GrantingObject, 230),
        (QueryKind::CreatorCounterCount, 150),
        (QueryKind::ProtectedByOpponent, 208),
        (QueryKind::ControlExchangePossible, 222),
        (QueryKind::ObjectColorMask, 122),
        (QueryKind::ObjectTimesMutated, 167),
        (QueryKind::ObjectAsTarget, 132),
        (QueryKind::ObjectExcessDamageThisTurn, 133),
        (QueryKind::DistinctManaCosts, 126),
    ];
    assert_eq!(QueryKind::ALL.as_slice(), queries.map(|(kind, _)| kind));
    for (kind, tag) in queries {
        assert_eq!(kind.tag(), tag);
        assert_eq!(QueryKind::from_tag(tag), Some(kind));
    }
    assert_eq!(QueryKind::from_tag(0), None);
    assert_eq!(QueryKind::from_tag(u8::MAX), None);
    let death_filters = [
        Filter::Controlled,
        Filter::Owned,
        Filter::Nontoken,
        Filter::ControlledNontoken,
        Filter::OwnedNontoken,
    ];
    assert_eq!(Filter::ALL.as_slice(), &death_filters);
    for (tag, filter) in (1u8..).zip(death_filters) {
        assert_eq!(filter.tag(), tag);
        assert_eq!(Filter::from_tag(tag), Some(filter));
    }
    for tag in [0, 6, 255] {
        assert_eq!(Filter::from_tag(tag), None);
    }

    assert_eq!(QueryKind::from_tag(u8::MAX), None);
    let proposals = [
        (ProposalKind::Damage, 1),
        (ProposalKind::LifeChange, 2),
        (ProposalKind::ZoneMove, 3),
        (ProposalKind::Draw, 4),
        (ProposalKind::CounterChange, 5),
        (ProposalKind::CreateToken, 6),
        (ProposalKind::CreateTokenCopy, 11),
        (ProposalKind::Discard, 7),
        (ProposalKind::TapState, 8),
        (ProposalKind::Reveal, 9),
        (ProposalKind::RecordChosenValue, 10),
        (ProposalKind::DestroyObjects, 12),
    ];
    assert_eq!(
        ProposalKind::ALL.as_slice(),
        proposals.map(|(kind, _)| kind)
    );
    for (kind, tag) in proposals {
        assert_eq!(kind.tag(), tag);
        assert_eq!(ProposalKind::from_tag(tag), Some(kind));
    }
    assert_eq!(ProposalKind::from_tag(0), None);
    assert_eq!(ProposalKind::from_tag(u8::MAX), None);
}

#[test]
fn creature_type_selector_keeps_existing_selector_tags_distinct() {
    use crate::SelectorKind;
    assert_eq!(SelectorKind::ObjectsInSetNotControlledByPlayer.tag(), 37);
    assert_eq!(SelectorKind::CreatureTypeOptions.tag(), 38);
    assert_eq!(SelectorKind::CounterKindsToRemove.tag(), 215);
    assert_eq!(SelectorKind::ObjectsInSetTargetOrSharedColor.tag(), 39);
    assert_eq!(SelectorKind::TopLibraryCardsOfPlayers.tag(), 40);
    assert_eq!(
        SelectorKind::ObjectsInSetSharingCreatureTypeWithAttachedObject.tag(),
        41
    );
    for kind in [
        SelectorKind::ObjectsInSetNotControlledByPlayer,
        SelectorKind::CreatureTypeOptions,
        SelectorKind::ObjectsInSetTargetOrSharedColor,
        SelectorKind::TopLibraryCardsOfPlayers,
        SelectorKind::ObjectsInSetSharingCreatureTypeWithAttachedObject,
        SelectorKind::ObjectsInSetEnchantableByObject,
        SelectorKind::ObjectsFromPair,
        SelectorKind::LandTypeOptions,
        SelectorKind::ObjectsDealtDamage,
        SelectorKind::DeathArrivalsOfCreaturesDamagedBySource,
        SelectorKind::CounterKindsForTransfer,
    ] {
        assert_eq!(SelectorKind::from_tag(kind.tag()), Some(kind));
    }
    assert_eq!(SelectorKind::ObjectsInSetEnchantableByObject.tag(), 42);
    assert_eq!(SelectorKind::ObjectsEnchantableByObject.tag(), 43);
    assert_eq!(
        SelectorKind::from_tag(43),
        Some(SelectorKind::ObjectsEnchantableByObject)
    );
    assert_eq!(SelectorKind::ObjectsFromPair.tag(), 44);
    assert_eq!(SelectorKind::LandTypeOptions.tag(), 45);
    assert_eq!(SelectorKind::ObjectsDealtDamage.tag(), 46);
    assert_eq!(
        SelectorKind::DeathArrivalsOfCreaturesDamagedBySource.tag(),
        47
    );
    assert_eq!(SelectorKind::CounterKindsForTransfer.tag(), 48);
    for (tag, kind) in [
        (50, SelectorKind::ObjectsInSetWithSupertype),
        (51, SelectorKind::ObjectsInSetWithAnySubtype),
        (52, SelectorKind::ObjectsInSetWithBasicLandType),
        (53, SelectorKind::ObjectsInSetByCardNames),
        (54, SelectorKind::ObjectsInSetByManaValue),
        (55, SelectorKind::ObjectsInRegionWithoutCardType),
        (56, SelectorKind::ObjectsInSetWithoutSupertype),
        (57, SelectorKind::ObjectsInSetTapped),
        (58, SelectorKind::ObjectsInSetInRegion),
        (59, SelectorKind::ObjectsInSetCanMoveToRegion),
        (60, SelectorKind::ObjectsInSetByPower),
        (61, SelectorKind::UnionOfOrderedObjectSubsets),
        (62, SelectorKind::ObjectsInSetWithCardProperty),
        (63, SelectorKind::ObjectsInGraveyardsOfPlayers),
        (64, SelectorKind::ObjectsInSetByRegionCardType),
        (65, SelectorKind::ObjectSetUnion),
        (66, SelectorKind::ObjectsInHandsOfPlayers),
        (236, SelectorKind::PlayersOfTheGame),
        (240, SelectorKind::BottomObjectsInRegion),
        (241, SelectorKind::TopObjectsThroughMatch),
        (242, SelectorKind::TopObjectsThroughManaValue),
    ] {
        assert_eq!(kind.tag(), tag);
        assert_eq!(SelectorKind::from_tag(tag), Some(kind));
    }
    assert_eq!(SelectorKind::from_tag(u8::MAX), None);
    for (tag, property) in [
        (1, crate::CardProperty::DoubleFaced),
        (2, crate::CardProperty::ManaCostContainsX),
    ] {
        assert_eq!(property.runtime_tag(), tag);
        assert_eq!(crate::CardProperty::from_runtime_tag(tag), Some(property));
    }
    assert_eq!(crate::CardProperty::from_runtime_tag(0), None);
}

#[test]
fn integrated_foundation_restrictions_have_distinct_stable_tags() {
    let kind = RestrictionKind::SelfSpellCostReductionIfTargetsTappedCreature;
    assert_eq!(kind.inputs(), &[crate::ValueType::Int]);
    assert_eq!(
        kind.required_capability(),
        Some(crate::Capability::CostCalculation)
    );
    for (kind, tag) in [
        (RestrictionKind::InstantSorcerySpellCostReduction, 113),
        (RestrictionKind::SpellCostReductionForChosenCardType, 147),
        (RestrictionKind::SpellCostReductionPerChosenColor, 217),
        (RestrictionKind::SpellCostReductionForCharacteristics, 148),
        (RestrictionKind::SpellCostReductionForSubtype, 149),
        (RestrictionKind::SpellCostReductionForEitherSubtype, 150),
        (RestrictionKind::SpellCostIncreaseForTypes, 151),
        (RestrictionKind::TapPowerBonus, 152),
        (RestrictionKind::SpellLimitPerTurn, 153),
        (
            RestrictionKind::SelfSpellCostReductionIfControlsSubtype,
            154,
        ),
        (RestrictionKind::CantBeBlockedByLowerPower, 122),
        (
            RestrictionKind::SelfSpellCostReductionIfTargetsTappedCreature,
            125,
        ),
        (RestrictionKind::FlashWithCleanupSacrifice, 127),
        (RestrictionKind::PlayLandsFromGraveyard, 128),
        (RestrictionKind::IncreaseLifeGain, 130),
        (RestrictionKind::MultiplyLifeGain, 243),
        (RestrictionKind::ProtectionFromArtifacts, 114),
        (RestrictionKind::ProtectionFromInstants, 144),
        (RestrictionKind::SelfSpellCostReductionByCount, 159),
    ] {
        assert_eq!(kind.tag(), tag);
        assert_eq!(RestrictionKind::from_tag(tag), Some(kind));
    }
    attached_restrictions::assert_contract();
}

#[test]
fn integrated_self_cost_and_required_block_tags_do_not_alias() {
    for (kind, tag, inputs) in [
        (
            RestrictionKind::SelfSpellCostReductionByCount,
            159,
            &[crate::ValueType::Int, crate::ValueType::Int][..],
        ),
        (RestrictionKind::MustBeBlockedIfAble, 124, &[][..]),
        (
            RestrictionKind::CantBlockUnlessControllerPays,
            134,
            &[crate::ValueType::Int][..],
        ),
        (
            RestrictionKind::CantBeBlockedExceptByThreeOrMore,
            131,
            &[][..],
        ),
        (
            RestrictionKind::SelfSpellCostReductionIfTargetsTappedCreature,
            125,
            &[crate::ValueType::Int][..],
        ),
    ] {
        assert_eq!(kind.tag(), tag);
        assert_eq!(RestrictionKind::from_tag(tag), Some(kind));
        assert_eq!(kind.inputs(), inputs);
    }
    attached_restrictions::assert_contract();
}

#[test]
fn citys_blessing_query_requires_player_bool_and_state_capability() {
    use crate::{Capability, NativeRegistry, Operation, Program, ProgramKind, Register, ValueType};
    let player = Register::new(0, ValueType::Player);
    let result = Register::new(1, ValueType::Bool);
    let program = Program {
        version: crate::IR_VERSION,
        continuation_version: crate::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: [Capability::StateQuery].into(),
        operations: vec![
            Operation::Query {
                out: result,
                kind: QueryKind::PlayerHasCitysBlessing,
                inputs: vec![player],
            },
            Operation::Return,
        ],
    };
    crate::verify(&program, &NativeRegistry::default()).unwrap();
    assert_eq!(
        QueryKind::from_tag(105),
        Some(QueryKind::PlayerHasCitysBlessing)
    );
    assert_eq!(QueryKind::from_tag(u8::MAX), None);
    let mut prior = program.clone();
    prior.version = 113;
    assert_eq!(
        crate::verify(&prior, &NativeRegistry::default())
            .unwrap_err()
            .kind,
        crate::VerificationErrorKind::UnsupportedIrVersion
    );
    let mut missing = program.clone();
    missing.required_capabilities.clear();
    assert!(crate::verify(&missing, &NativeRegistry::default()).is_err());
    let mut wrong_input = program.clone();
    let object = Register::new(0, ValueType::Object);
    wrong_input.parameters = vec![object];
    wrong_input.operations[0] = Operation::Query {
        out: result,
        kind: QueryKind::PlayerHasCitysBlessing,
        inputs: vec![object],
    };
    assert!(crate::verify(&wrong_input, &NativeRegistry::default()).is_err());
    let mut wrong = program;
    wrong.operations[0] = Operation::Query {
        out: Register::new(1, ValueType::Int),
        kind: QueryKind::PlayerHasCitysBlessing,
        inputs: vec![player],
    };
    assert!(crate::verify(&wrong, &NativeRegistry::default()).is_err());
}

#[test]
fn graveyard_redirect_restriction_and_ir_refuse_unknown_versions() {
    let kind = RestrictionKind::ControllerCreatureSpellsCantBeCountered;
    assert_eq!(RestrictionKind::from_tag(141), None);
    assert_eq!(
        RestrictionKind::from_tag(142),
        Some(RestrictionKind::ControllerCreatureSpellsCantBeCountered)
    );
    assert_eq!(
        RestrictionKind::from_tag(144),
        Some(RestrictionKind::ProtectionFromInstants)
    );
    let chosen_type_cost = RestrictionKind::SpellCostReductionForChosenCardType;
    assert_eq!(chosen_type_cost.tag(), 147);
    assert_eq!(RestrictionKind::from_tag(147), Some(chosen_type_cost));
    assert_eq!(chosen_type_cost.inputs(), &[crate::ValueType::Int]);
    assert_eq!(RestrictionKind::from_tag(u8::MAX), None);
    assert!(kind.inputs().is_empty());
    let registry = crate::NativeRegistry::default();
    let mut program = crate::mutate_resolution_program();
    crate::verify(&program, &registry).unwrap();
    assert_eq!(program.version, crate::IR_VERSION);
    for prior_version in 137..crate::IR_VERSION {
        program.version = prior_version;
        assert_eq!(
            crate::verify(&program, &registry).unwrap_err().kind,
            crate::VerificationErrorKind::UnsupportedIrVersion
        );
    }
}

#[test]
fn zirda_nonmana_restriction_has_a_distinct_catalog_tag() {
    let kind = RestrictionKind::NonmanaActivationCostReduction;
    assert_eq!(kind.tag(), 143);
    assert_eq!(RestrictionKind::from_tag(143), Some(kind));
    assert_eq!(
        RestrictionKind::from_tag(144),
        Some(RestrictionKind::ProtectionFromInstants)
    );
    assert_eq!(RestrictionKind::from_tag(u8::MAX), None);
    assert_eq!(kind.inputs(), &[crate::ValueType::Int]);
}

#[test]
fn provisional_clear_object_status_has_a_distinct_fail_closed_action_tag() {
    let kind = ActionKind::ClearObjectStatus;
    assert_eq!(kind.tag(), 300);
    assert_eq!(ActionKind::from_tag(300), Some(kind));
    assert_eq!(
        ActionKind::from_tag(301),
        Some(ActionKind::PhaseOutControlledPermanents)
    );
    assert_eq!(ActionKind::from_tag(u16::MAX), None);
    assert_eq!(
        kind.contract().inputs,
        &[crate::ValueType::Target, crate::ValueType::Int]
    );
}

#[test]
fn provisional_odd_source_damage_rule_is_distinct_and_rejects_unknown_tag() {
    let kind = RestrictionKind::DoubleDamageFromControlledOddManaSources;
    assert_eq!(kind.tag(), 146);
    assert_eq!(RestrictionKind::from_tag(146), Some(kind));
    assert_eq!(RestrictionKind::from_tag(u8::MAX), None);
    assert!(kind.inputs().is_empty());
}

#[test]
fn graveyard_name_cost_reduction_has_its_own_typed_restriction() {
    use crate::{Capability, NativeRegistry, Operation, Program, ProgramKind, Register, ValueType};
    let kind = RestrictionKind::SpellCostReductionPerGraveyardName;
    assert_eq!(kind.tag(), 251);
    assert_eq!(RestrictionKind::from_tag(251), Some(kind));
    assert_eq!(RestrictionKind::from_tag(255), None);
    assert_eq!(
        RestrictionKind::from_tag(147),
        Some(RestrictionKind::SpellCostReductionForChosenCardType)
    );
    assert_eq!(
        RestrictionKind::from_tag(249),
        Some(RestrictionKind::SelfSpellCostIncreaseIfTargetMatches)
    );
    assert_eq!(
        RestrictionKind::from_tag(252),
        Some(RestrictionKind::CommanderSpellCostReductionPerCast)
    );
    assert_eq!(kind.inputs(), &[ValueType::Int]);
    assert_eq!(
        kind.required_capability(),
        Some(Capability::CostCalculation)
    );

    let amount = Register::new(0, ValueType::Int);
    let program = Program {
        version: crate::IR_VERSION,
        continuation_version: crate::CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: [Capability::CostCalculation].into(),
        operations: vec![
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::EmitRestriction {
                kind,
                inputs: vec![amount],
            },
            Operation::Return,
        ],
    };
    let registry = NativeRegistry::default();
    assert!(crate::verify(&program, &registry).is_ok());
    let mut missing_capability = program.clone();
    missing_capability.required_capabilities.clear();
    assert!(crate::verify(&missing_capability, &registry).is_err());
    let mut wrong_kind = program.clone();
    wrong_kind.kind = ProgramKind::Resolution;
    assert!(crate::verify(&wrong_kind, &registry).is_err());
    let mut missing_operand = program.clone();
    missing_operand.operations[1] = Operation::EmitRestriction {
        kind,
        inputs: vec![],
    };
    assert!(crate::verify(&missing_operand, &registry).is_err());
    let mut extra_operand = program.clone();
    extra_operand.operations[1] = Operation::EmitRestriction {
        kind,
        inputs: vec![amount, amount],
    };
    assert!(crate::verify(&extra_operand, &registry).is_err());
    let mut wrong_type = program;
    let boolean = Register::new(0, ValueType::Bool);
    wrong_type.operations[0] = Operation::ConstBool {
        out: boolean,
        value: true,
    };
    wrong_type.operations[1] = Operation::EmitRestriction {
        kind,
        inputs: vec![boolean],
    };
    assert!(crate::verify(&wrong_type, &registry).is_err());
}

#[test]
fn matching_chosen_colors_reads_source_and_observed_object() {
    use crate::{Capability, ProgramQuery, ValueType};
    let contract = QueryKind::MatchingChosenColors.contract();
    assert_eq!(contract.inputs, &[ValueType::Object, ValueType::Object]);
    assert_eq!(contract.output, ValueType::Int);
    assert_eq!(contract.capability, Some(Capability::StateQuery));
    assert_eq!(QueryKind::from_tag(u8::MAX), None);
    assert_eq!(RestrictionKind::from_tag(u8::MAX), None);
}

#[test]
fn distinct_mana_cost_query_contract() {
    use crate::{Capability, MAXIMUM_BOUNDED_ITEMS, ProgramQuery, ValueType};
    let contract = QueryKind::DistinctManaCosts.contract();
    assert_eq!(contract.inputs, &[ValueType::ObjectSet]);
    assert_eq!(contract.output, ValueType::Int);
    assert_eq!(contract.capability, Some(Capability::StateQuery));
    assert_eq!(
        contract.maximum_additional_work,
        u64::from(MAXIMUM_BOUNDED_ITEMS) * 4
    );
    assert_eq!(QueryKind::DistinctManaCosts.tag(), 126);
    assert_eq!(QueryKind::from_tag(126), Some(QueryKind::DistinctManaCosts));
    assert_eq!(QueryKind::from_tag(u8::MAX), None);
}
