use super::CharacteristicCaptureKind as K;
use super::CharacteristicEffectOperation as Op;
use super::*;
use crate::state::{CharacteristicRules, Color, EffectKindId};
use vizier_content_magic::{AbilityDefId, BasicLandType, CardTypeId, KeywordAbilityId, SubtypeId};
use vizier_core::PlayerId;

fn cases() -> Vec<(Op, Vec<(usize, K)>)> {
    vec![
        (
            Op::SetCardName {
                target_capture: 0,
                name_capture: 1,
            },
            vec![(0, K::Object), (1, K::CardName)],
        ),
        (
            Op::AddPowerToughness {
                target_capture: 2,
                power_capture: 0,
                toughness_capture: 1,
            },
            vec![(2, K::Object), (0, K::Integer), (1, K::Integer)],
        ),
        (
            Op::ChangeCapturedCardTypes {
                target_capture: 0,
                card_types_capture: 1,
                type_change_capture: 2,
                subtype_capture: 3,
            },
            vec![
                (0, K::Object),
                (1, K::Integer),
                (2, K::Integer),
                (3, K::Integer),
            ],
        ),
        (
            Op::SetPowerToughness {
                target_capture: 0,
                power_capture: None,
                toughness_capture: Some(1),
            },
            vec![(0, K::Object), (1, K::Integer)],
        ),
        (
            Op::SetController {
                target_capture: 0,
                controller_capture: 1,
            },
            vec![(0, K::Object), (1, K::Player)],
        ),
        (
            Op::SetColor {
                target_capture: 0,
                color_capture: 1,
            },
            vec![(0, K::Object), (1, K::Color)],
        ),
        (
            Op::GrantKeyword {
                target_capture: 0,
                keyword_capture: 1,
            },
            vec![(0, K::Object), (1, K::Keyword)],
        ),
        (
            Op::GrantLandTypeLandwalk {
                target_capture: 0,
                land_type_capture: 1,
                snow: false,
            },
            vec![(0, K::Object), (1, K::LandType)],
        ),
        (
            Op::GrantAbility {
                target_capture: 0,
                ability_capture: 1,
            },
            vec![(0, K::Object), (1, K::Ability)],
        ),
        (
            Op::RemoveKeyword { keyword_capture: 0 },
            vec![(0, K::Keyword)],
        ),
        (
            Op::SetBasicLandType {
                target_capture: 0,
                subtype: SubtypeId::from_index(1),
                mana_ability: AbilityDefId::from_index(2),
            },
            vec![(0, K::Object)],
        ),
        (
            Op::SubstituteBasicLandType {
                target_capture: 0,
                from_capture: 1,
                to_capture: 2,
            },
            vec![(0, K::Object), (1, K::BasicLandType), (2, K::BasicLandType)],
        ),
        (
            Op::SubstituteColor {
                target_capture: 0,
                from_capture: 1,
                to_capture: 2,
            },
            vec![(0, K::Object), (1, K::Color), (2, K::Color)],
        ),
        (
            Op::AddCardType {
                card_type: CardTypeId::from_index(3),
            },
            vec![],
        ),
        (Op::SetColorless { target_capture: 0 }, vec![(0, K::Object)]),
        (Op::BecomeAura, vec![]),
        (
            Op::RemoveAbility { ability_capture: 0 },
            vec![(0, K::Ability)],
        ),
        (Op::RemoveAllAbilities, vec![]),
        (Op::SetPowerToughnessToManaValue, vec![]),
    ]
}

fn value(kind: K) -> TypedValue<u32, ()> {
    match kind {
        K::CardName => TypedValue::CardName(vizier_content_magic::CardNameId::from_index(2)),
        K::Object => TypedValue::Object(7),
        K::Integer => TypedValue::Integer(3.into()),
        K::Player => TypedValue::Player(PlayerId(1)),
        K::Color => TypedValue::Color(Color::Blue),
        K::Keyword => TypedValue::KeywordAbility(KeywordAbilityId::from_index(2)),
        K::Ability => TypedValue::AbilityDefinition(AbilityDefId::from_index(2)),
        K::BasicLandType => TypedValue::BasicLandType(BasicLandType::Island),
        K::LandType => {
            TypedValue::Integer(i64::from(vizier_content_magic::LandType::Desert.tag()).into())
        }
    }
}

#[test]
fn characteristic_capture_metadata_covers_all_operation_readers() {
    let mut rules = CharacteristicRules::default();
    assert!(rules.effect_operation(EffectKindId(99)).is_none());
    for (index, (operation, expected)) in cases().into_iter().enumerate() {
        let id = EffectKindId(u32::try_from(index).unwrap());
        rules.register_effect_operation(id, operation).unwrap();
        let registered = rules.effect_operation(id).unwrap();
        assert_eq!(registered, operation);
        let mut visited = Vec::new();
        registered
            .visit_captures(|index, kind| {
                visited.push((index, kind));
                Ok::<_, ()>(())
            })
            .unwrap();
        assert_eq!(visited, expected);
        let mut values = vec![TypedValue::Bool(false); expected.len()];
        for (index, kind) in &expected {
            values[*index] = value(*kind);
        }
        assert_eq!(registered.validate_capture_shape(&values), Ok(()));
        values.push(TypedValue::Bool(true));
        assert_eq!(
            registered.validate_capture_shape(&values),
            Err(CharacteristicError::InvalidEffectCapture)
        );
        values.pop();
        for index in 0..values.len() {
            let mut wrong = values.clone();
            wrong[index] = TypedValue::Component(());
            assert_eq!(
                registered.validate_capture_shape(&wrong),
                Err(CharacteristicError::InvalidEffectCapture)
            );
        }
        if !values.is_empty() {
            values.pop();
            assert_eq!(
                registered.validate_capture_shape(&values),
                Err(CharacteristicError::MissingEffectCapture)
            );
        }
    }
}

#[test]
fn characteristic_capture_shape_keeps_shared_slots_and_rejects_hidden_extra_fields() {
    let operation = Op::SetPowerToughness {
        target_capture: 0,
        power_capture: Some(1),
        toughness_capture: Some(1),
    };
    let values = vec![value(K::Object), value(K::Integer)];
    assert_eq!(operation.validate_capture_shape(&values), Ok(()));
    let mut visits = Vec::new();
    operation
        .visit_captures(|index, _| {
            visits.push(index);
            Ok::<_, ()>(())
        })
        .unwrap();
    assert_eq!(visits, vec![0, 1, 1]);
    for operation in [
        Op::SetPowerToughness {
            target_capture: 0,
            power_capture: Some(0),
            toughness_capture: None,
        },
        Op::SetPowerToughness {
            target_capture: 0,
            power_capture: None,
            toughness_capture: None,
        },
        Op::RemoveAllAbilities,
    ] {
        assert_eq!(
            operation.validate_capture_shape(&values),
            Err(CharacteristicError::InvalidEffectCapture)
        );
    }
    let hole = Op::RemoveKeyword { keyword_capture: 1 };
    assert_eq!(
        hole.validate_capture_shape(&[value(K::Integer), value(K::Keyword)]),
        Err(CharacteristicError::InvalidEffectCapture)
    );
    let far = Op::RemoveKeyword {
        keyword_capture: usize::MAX,
    };
    assert_eq!(
        far.validate_capture_shape(&values),
        Err(CharacteristicError::MissingEffectCapture)
    );
    let mut visited = 0;
    assert_eq!(
        operation.visit_captures(|_, _| {
            visited += 1;
            Err(())
        }),
        Err(())
    );
    assert_eq!(visited, 1);
}

#[test]
fn a_smaller_color_set_repeats_its_last_operand() {
    let operation = Op::SetColors {
        target_capture: 0,
        color_captures: [1, 2, 2, 2, 2],
    };
    let values = vec![value(K::Object), value(K::Color), value(K::Color)];
    assert_eq!(operation.validate_capture_shape(&values), Ok(()));
    assert_eq!(
        operation.validate_capture_shape(&values[..2]),
        Err(CharacteristicError::MissingEffectCapture)
    );
}
