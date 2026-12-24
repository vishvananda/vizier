use super::{LinkedExileProcedureKind as Exile, RandomHandProcedureKind as Hand};
type Resource = super::ResourceSequenceKind<i64>;

#[test]
fn procedure_tags_and_choice_requirements_are_stable() {
    for (kind, tag, choice) in [
        (Hand::RevealAndDiscardRandomCreature, 1, false),
        (Hand::RevealRandomCardForConditionalLife, 2, true),
        (Hand::RevealRandomCardAndExchangeOwnership, 3, false),
    ] {
        assert_eq!(kind.tag(), tag);
        assert_eq!(Hand::from_operand(i64::from(tag)), Some(kind));
        assert_eq!(kind.requires_player_choice(), choice);
    }
    for (kind, tag) in [
        (Exile::RetainTarget, 1),
        (Exile::RetainTargetAndAurasUntilSourceLeavesOrUntaps, 2),
        (Exile::SacrificeSourceAndReturn, 3),
        (Exile::UntilSourceLeaves, 4),
        (Exile::ExileAndReturnTransformed, 5),
        (Exile::ImprintTarget, 6),
        (Exile::WhileSourceRemains, 7),
        (Exile::ReturnChampion, 8),
        (Exile::ExileLinkedTarget, 9),
        (Exile::ReturnAtNextEndStep, 10),
        (Exile::ReturnDelayedGroup, 11),
        (Exile::ExileAndReturnTransformedUnderOwner, 12),
    ] {
        assert_eq!(kind.tag(), tag);
        assert_eq!(Exile::from_operand(i64::from(tag)), Some(kind));
    }
    assert_eq!(Hand::from_operand(4), None);
    assert_eq!(Hand::from_operand(5), None);
    assert_eq!(Hand::from_operand(7), None);
    assert_eq!(Hand::from_operand(8), None);
    assert_eq!(Hand::from_operand(10), None);
    assert_eq!(Hand::from_operand(11), None);
    assert_eq!(Hand::from_operand(12), None);
    for invalid in [i64::MIN, -1, 0, 13, 256, 257, i64::MAX] {
        assert_eq!(Hand::from_operand(invalid), None);
        assert_eq!(Exile::from_operand(invalid), None);
    }
    assert_eq!(crate::ActionKind::Champion.tag(), 227);
    assert_eq!(crate::LINKED_EXILE_RETAIN_TARGET, 1);
    assert_eq!(crate::LINKED_EXILE_RETAIN_WITH_AURAS, 2);
    assert_eq!(crate::LINKED_EXILE_SACRIFICE_AND_RETURN, 3);
    assert_eq!(crate::LINKED_EXILE_UNTIL_SOURCE_LEAVES, 4);
    assert_eq!(crate::RANDOM_HAND_DISCARD_CREATURE, 1);
    assert_eq!(crate::RANDOM_HAND_CONDITIONAL_LIFE, 2);
    assert_eq!(crate::RANDOM_HAND_OWNERSHIP_EXCHANGE, 3);
}

#[test]
fn resource_modes_round_trip_their_own_parameters() {
    for (kind, operands) in [
        (Resource::FractionalLoss { divisor: 1 }, (1, 1)),
        (Resource::FractionalLoss { divisor: 2 }, (1, 2)),
        (Resource::FractionalLoss { divisor: 3 }, (1, 3)),
        (
            Resource::FractionalLoss { divisor: i64::MAX },
            (1, i64::MAX),
        ),
        (Resource::OptionalDiscardThenDamage { maximum: 0 }, (2, 0)),
        (Resource::OptionalDiscardThenDamage { maximum: 2 }, (2, 2)),
        (Resource::OptionalDiscardThenDamage { maximum: 3 }, (2, 3)),
        (
            Resource::OptionalDiscardThenDamage { maximum: i64::MAX },
            (2, i64::MAX),
        ),
        (Resource::CoordinatedTapAndLandDestruction, (3, 0)),
        (Resource::EachPlayerMayPutPermanentFromHand, (4, 0)),
        (Resource::OptionalTopCardAnte { life_total: 0 }, (5, 0)),
        (Resource::OptionalTopCardAnte { life_total: 20 }, (5, 20)),
    ] {
        assert_eq!(kind.operands(), operands);
        assert_eq!(Resource::from_operands(operands.0, operands.1), Some(kind));
    }
    assert_eq!(crate::EACH_PLAYER_RESOURCE_FRACTIONAL_LOSS, 1);
    assert_eq!(crate::EACH_PLAYER_RESOURCE_OPTIONAL_DISCARD_DAMAGE, 2);
    assert_eq!(crate::EACH_PLAYER_RESOURCE_COORDINATED_LAND_SELECTION, 3);
    assert_eq!(crate::EACH_PLAYER_RESOURCE_PUT_PERMANENT_FROM_HAND, 4);
    assert_eq!(
        super::ResourceSequenceKind::<u16>::FractionalLoss { divisor: u16::MAX }.operands(),
        (1, 65_535)
    );
    assert_eq!(
        super::ResourceSequenceKind::<u16>::OptionalDiscardThenDamage { maximum: 2 }.operands(),
        (2, 2)
    );
}

#[test]
fn resource_modes_reject_unknown_tags_and_invalid_parameters() {
    for mode in [i64::MIN, -1, 0, 6, 256, 257, i64::MAX] {
        for parameter in [0, 1, 3] {
            assert_eq!(Resource::from_operands(mode, parameter), None);
        }
    }
    for mode in 1..=5 {
        for parameter in [i64::MIN, -1] {
            assert_eq!(Resource::from_operands(mode, parameter), None);
        }
    }
    assert_eq!(Resource::from_operands(1, 0), None);
    for mode in [3, 4] {
        for parameter in [1, 2, 65_535, i64::MAX] {
            assert_eq!(Resource::from_operands(mode, parameter), None);
        }
    }
}
