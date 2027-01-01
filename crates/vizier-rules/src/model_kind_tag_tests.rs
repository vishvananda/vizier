use super::{ActionKind, ObjectRelationKind, RestrictionKind};

#[test]
fn merged_action_tags_preserve_target_meanings_and_operands() {
    use super::ValueType;
    super::reattach_trigger_action_contract_tests::attach_source_action_is_available_during_trigger_resolution();
    super::venture_action_contract::tests::venture_requires_public_player_selection_and_a_typed_continuation();

    for (kind, tag, inputs) in [
        (ActionKind::DamageControllerWhenSourceDestroyed, 128, 4),
        (ActionKind::ThisTurnDrawnCardsLifeSettlement, 129, 4),
        (ActionKind::TapTargetForManaValue, 130, 3),
        (ActionKind::DealSacrificedPowerDamageAndExile, 134, 3),
        (ActionKind::InstallObjectDamagePrevention, 135, 1),
        (
            ActionKind::InstallAttackingCreaturesWithoutFlyingDamagePrevention,
            136,
            1,
        ),
        (ActionKind::AttachSourceToTarget, 137, 1),
        (ActionKind::TurnSourceFaceUp, 138, 1),
        (ActionKind::Fight, 140, 2),
        (ActionKind::Proliferate, 141, 2),
        (ActionKind::Explore, 142, 2),
        (ActionKind::Amass, 143, 3),
        (ActionKind::MadnessChoice, 144, 0),
        (ActionKind::Connive, 145, 3),
        (ActionKind::SubsetPhaseOut, 146, 1),
        (ActionKind::PhaseOutControlledPermanents, 301, 1),
        (ActionKind::MergeMutatingSpell, 161, 3),
    ] {
        assert_eq!(kind.tag(), tag);
        assert_eq!(ActionKind::from_tag(tag), Some(kind));
        assert_eq!(kind.contract().inputs.len(), inputs);
    }
    assert_eq!(
        ActionKind::DealSacrificedPowerDamageAndExile
            .contract()
            .inputs,
        &[ValueType::Target, ValueType::ObjectSet, ValueType::Object]
    );
    for (kind, tag, inputs) in [
        (
            RestrictionKind::TargetedActivatedAbilityCostModification,
            87,
            8,
        ),
        (
            RestrictionKind::SpellCostReductionWhenTargetingSource,
            88,
            1,
        ),
        (RestrictionKind::CanBlockAnyNumber, 89, 0),
        (RestrictionKind::MustBeBlockedByAllFlying, 90, 0),
        (RestrictionKind::MorphCostIncrease, 91, 1),
        (RestrictionKind::CanBlockOnlyFlying, 99, 0),
        (RestrictionKind::OpponentsMustChooseFlagbearer, 135, 0),
        (RestrictionKind::AdditionalVote, 129, 1),
        (RestrictionKind::ControllerDevotionBonus, 233, 1),
        (RestrictionKind::CantAttackSourceController, 136, 0),
        (
            RestrictionKind::CantAttackSourceControllerOrPlaneswalkers,
            173,
            0,
        ),
        (
            RestrictionKind::CantAttackSourceControllerUnlessPaid,
            197,
            1,
        ),
        (
            RestrictionKind::CantAttackSourceControllerOrPlaneswalkersUnlessPaid,
            198,
            1,
        ),
        (
            RestrictionKind::CantAttackSourceControllersPlaneswalkersUnlessPaid,
            199,
            1,
        ),
    ] {
        assert_eq!(kind.tag(), tag);
        assert_eq!(RestrictionKind::from_tag(tag), Some(kind));
        assert_eq!(kind.inputs().len(), inputs);
    }
}

#[test]
fn drk_kind_tags_are_unique_and_round_trip() {
    for (kind, tag) in [
        (ObjectRelationKind::CombatOpponent, 1),
        (ObjectRelationKind::CombatBandmate, 2),
        (ObjectRelationKind::Attachment, 3),
        (ObjectRelationKind::SharesCreatureType, 4),
        (ObjectRelationKind::CurrentBlockers, 5),
        (ObjectRelationKind::CombatOpponentThisTurn, 6),
        (ObjectRelationKind::DefendingPlayerPermanents, 7),
        (ObjectRelationKind::Attachments, 8),
        (ObjectRelationKind::Paired, 9),
    ] {
        assert_eq!(kind.runtime_tag(), tag);
        assert_eq!(ObjectRelationKind::from_runtime_tag(tag), Some(kind));
    }
    assert_eq!(ObjectRelationKind::from_runtime_tag(0), None);
    assert_eq!(ObjectRelationKind::from_runtime_tag(10), None);

    let mut action_tags = ActionKind::ALL
        .iter()
        .map(|kind| kind.tag())
        .collect::<Vec<_>>();
    action_tags.sort_unstable();
    action_tags.dedup();
    assert_eq!(action_tags.len(), ActionKind::ALL.len());
    assert!(
        ActionKind::ALL
            .iter()
            .all(|kind| ActionKind::from_tag(kind.tag()) == Some(*kind))
    );

    let mut restriction_tags = RestrictionKind::ALL
        .iter()
        .map(|kind| kind.tag())
        .collect::<Vec<_>>();
    restriction_tags.sort_unstable();
    restriction_tags.dedup();
    assert_eq!(restriction_tags.len(), RestrictionKind::ALL.len());
    assert!(
        RestrictionKind::ALL
            .iter()
            .all(|kind| RestrictionKind::from_tag(kind.tag()) == Some(*kind))
    );
}
