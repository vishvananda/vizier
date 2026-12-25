use super::*;

pub(crate) fn creature_type_values_round_trip_without_losing_their_domain() {
    for id in [0, 17, u32::MAX] {
        let value = DecisionValue::CreatureType(vizier_content_magic::SubtypeId::from_index(id));
        assert_eq!(decode(encode(value)).unwrap(), value);
        let evaluated = value.evaluation_value();
        assert_eq!(
            super::super::evaluation_value::decode(super::super::evaluation_value::encode(
                &evaluated
            ))
            .unwrap(),
            evaluated
        );
        assert_eq!(value.domain(), vizier_rules::ScalarChoiceKind::CreatureType);
        assert_eq!(
            domain(u32::from(value.domain().tag())).unwrap(),
            value.domain()
        );
    }
    assert!(domain(0).is_err());
    assert!(domain(256).is_err());
    assert_eq!(
        domain(6).unwrap(),
        vizier_rules::ScalarChoiceKind::VoteOption
    );
    assert_eq!(domain(7).unwrap(), vizier_rules::ScalarChoiceKind::LandType);
    assert_eq!(domain(9).unwrap(), vizier_rules::ScalarChoiceKind::Player);
    assert_eq!(
        domain(10).unwrap(),
        vizier_rules::ScalarChoiceKind::Opponent
    );
    assert_eq!(
        domain(15).unwrap(),
        vizier_rules::ScalarChoiceKind::OtherPlayer
    );
    assert_eq!(
        domain(25).unwrap(),
        vizier_rules::ScalarChoiceKind::CreatureTypeExceptWall
    );
    assert!(domain(0x1000).is_err());
    assert!(domain(0x1200).is_err());
    assert!(domain(0x2000 | (5 << 6) | 4).is_err());
    for (min, max) in [(0, 10), (0, 13), (1, 5), (0, 62)] {
        let range = vizier_rules::ScalarChoiceKind::NumberRange { min, max };
        assert_eq!(domain(range.wire_tag()).unwrap(), range);
    }
    for mask in [0_u16, 0b0010, 0b1010, 0xFFFF] {
        let subset = vizier_rules::ScalarChoiceKind::PlayerSubset(mask);
        assert_eq!(domain(subset.wire_tag()).unwrap(), subset);
    }
    assert!(domain(0x1_0000 - 1).is_err());
    assert!(domain(0x2_0000).is_err());
    for index in [0_u32, 3, 15] {
        let value = DecisionValue::Player(vizier_core::PlayerId(index));
        assert!(value.is_in(vizier_rules::ScalarChoiceKind::PlayerSubset(1 << index)));
        assert!(!value.is_in(vizier_rules::ScalarChoiceKind::PlayerSubset(0)));
    }
    assert!(
        !DecisionValue::Player(vizier_core::PlayerId(16))
            .is_in(vizier_rules::ScalarChoiceKind::PlayerSubset(0xFFFF))
    );
    for mask in [
        vizier_content_magic::DeckCardType::ALL_MASK,
        vizier_content_magic::DeckCardType::PERMANENT_MASK,
        vizier_content_magic::DeckCardType::Creature.bit()
            | vizier_content_magic::DeckCardType::Land.bit(),
    ] {
        let subset = vizier_rules::ScalarChoiceKind::CardTypeSubset(mask);
        assert_eq!(domain(subset.wire_tag()).unwrap(), subset);
    }
    for kind in vizier_content_magic::DeckCardType::ALL {
        let value = DecisionValue::CardType(kind);
        assert_eq!(decode(encode(value)).unwrap(), value);
        assert!(value.is_in(vizier_rules::ScalarChoiceKind::CardTypeSubset(
            vizier_content_magic::DeckCardType::ALL_MASK
        )));
    }
    for gap in [16, 17, 26, 32, 63, 192] {
        assert!(domain(gap).is_err());
    }
    for index in [0, 1, 62] {
        let value = DecisionValue::VoteOption(index);
        assert_eq!(decode(encode(value)).unwrap(), value);
    }
    for index in [63, u16::MAX] {
        assert!(decode(encode(DecisionValue::VoteOption(index))).is_err());
    }
}

#[test]
fn counter_kind_round_trips_in_public_and_retained_choices() {
    use crate::state::{CounterKindId, EvaluationValue};
    use crate::wire::evaluation_value;

    let donor = vizier_core::ObjectId::from_parts(3, 2);
    for id in [1, 14, u32::MAX] {
        let choice = DecisionValue::CounterKind(CounterKindId(id));
        let encoded = encode(choice);
        assert!(
            matches!(encoded.kind, Some(wire::decision_value::Kind::CounterKind(counter)) if counter.value == id)
        );
        assert_eq!(decode(encoded).unwrap(), choice);
        assert_eq!(choice.domain(), vizier_rules::ScalarChoiceKind::CounterKind);
        assert_eq!(domain(8).unwrap(), choice.domain());
        for value in [
            choice.evaluation_value(),
            EvaluationValue::CounterKindOptions(Some(crate::state::CounterHolder::Object(donor))),
            EvaluationValue::CounterKindOptions(None),
        ] {
            assert_eq!(
                evaluation_value::decode(evaluation_value::encode(&value)).unwrap(),
                value
            );
        }
    }
}
