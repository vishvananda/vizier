use crate::effect::{EffectPrimitive, EffectVocabulary};
use crate::{
    AbilityAst, AbilitySpec, AbilityVocabulary, GrantedAbility, NormalizationVocabulary,
    SpellParts, StaticParts,
};
use std::convert::Infallible;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Vocabulary;

impl crate::characteristics::CharacteristicKeys<2> for Vocabulary {
    type Key = u8;
    const KEYS: [u8; 2] = [11, 29];
}
#[derive(Debug, Clone, PartialEq, Eq)]
enum Recipient {
    Unit(u16),
    Seat(u8),
}
impl crate::characteristics::CharacteristicKeys<3> for Vocabulary {
    type Key = u8;
    const KEYS: [u8; 3] = [11, 29, 47];
}

impl<const N: usize> EffectVocabulary<N> for Vocabulary
where
    Vocabulary: crate::characteristics::CharacteristicKeys<N>,
{
    type CountedRevealReward = ();
    type Voting = std::convert::Infallible;
    type ResourcePaymentKind = ();
    type ResourceKindSource = u16;
    type ResourceKind = u8;
    type ResourceRecipient = ();
    type ResourceCount = u16;
    type ResourceValidation = ();
    type CreationTrigger = std::convert::Infallible;
    type CreationToken = ();
    type StoredIntegerRecipient = Recipient;
    type StoredIntegerSlot = (u8, u16);
    type SearchPlan = (Recipient, u16);
    type ShuffleRegion = (Recipient, u8);
    type ObjectOwner = Recipient;
    type RegionCardRegion = u8;
    type RegionCardFilter = std::convert::Infallible;
    type CopySubject = u16;
    type CopySpec = u16;
    type Designation = u8;
    type ObjectDesignation = u8;
    type DesignationRecipient = u8;
    type LifeAmount = i64;
    type LifeRecipient = u8;
    type DrawCount = u8;
    type DrawLifeCount = u8;
    type DrawRecipient = u8;
    type DamagePermanentTypes = Vec<u8>;
    type DamageSubtypes = Vec<u8>;
    type DamageKeyword = Option<u8>;
    type DamageAmount = i32;
    type DamageRecipient = Recipient;
    type DamageKind = ();
    type PreventionAmount = Option<u32>;
    type PreventionSubject = Vec<Recipient>;
    type DamageSource = Option<u16>;
    type PreventionKind = u8;
    type PreventionRider = Vec<u16>;
    type ReplacementAmount = u32;
    type ReplacementRecipient = Recipient;
    type ReplacementOutcome = Recipient;
    type Characteristics = Self;
    type CharacteristicAmount = i32;
    type StaticCharacteristicAmount = i64;
    type CharacteristicExpression = i16;
    type BaseCharacteristicValue = [Option<i16>; N];
    type CharacteristicRecipient = Recipient;
    type CharacteristicSelector = Vec<Recipient>;
    type CharacteristicCount = u16;
    type LinkedMovementRecipient = u8;
    type LinkedMovementKind = u8;
    type OptionalEffect = u16;
    type MovementDestination = (u16, Option<u8>);
    type MovementFollowup = Option<Vec<u16>>;
    type MovementObject = Recipient;
    type MovementEntry = (bool, Vec<u8>);
    type TargetMovement = (u16, Option<u8>);
    type MovementSetSelection = (Vec<Recipient>, Option<u8>);
    type AttachedMovementPolicy = (bool, Vec<u8>);
    type CounterChangeAmount = (i64, Option<u16>);
    type CounterRecipient = Recipient;
    type CounterSetSelection = Vec<Recipient>;
    type CounterKind = u8;
    type PlayerCounterAmount = i64;
    type PlayerCounterRecipients = Vec<u8>;
    type CounterDistributionAmount = (u8, Option<u16>);
    type CounterCountSource = u8;
    type CharacteristicSetSelection = Vec<Recipient>;
    type CharacteristicRider = Vec<u16>;
}
impl AbilityVocabulary for Vocabulary {
    type Activation = ();
    type AdditionalCost = ();
    type Target = Recipient;
    type ModeChoice = ();
    type Effect = EffectPrimitive<Self>;
    type Duration = u16;
    type Trigger = ();
    type Zone = u8;
    type Spell = SpellParts<Self>;
    type Condition = Infallible;
    type Selector = ();
}
impl NormalizationVocabulary for Vocabulary {
    fn activation_zones((): &()) -> Vec<u8> {
        Vec::new()
    }
    fn spell_parts(spell: &SpellParts<Self>) -> SpellParts<Self> {
        spell.clone()
    }
    fn grant_parts(grant: &GrantedAbility<'_, Self>) -> StaticParts<Self> {
        match grant.condition {
            Some(impossible) => match *impossible {},
            None => unreachable!("the reference vocabulary has no granted abilities"),
        }
    }
}

fn exclusive_designation_keeps_game_vocabulary_and_recipient_through_normalization() {
    let effect = EffectPrimitive::<Vocabulary>::AssignExclusiveDesignation {
        designation: 19,
        recipient: 2,
    };
    let parts = SpellParts::<Vocabulary> {
        active_zones: vec![3],
        additional_costs: Vec::new(),
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![effect.clone()],
        duration: None,
    };
    let spec = AbilitySpec::from_ast(&AbilityAst::<Vocabulary>::SpellEffects(parts));
    assert_eq!(spec.effects, [effect]);
    assert!(spec.targets.is_empty());
}

#[test]
fn neutral_shields_keep_order_predicates_riders_and_duration_through_normalization() {
    let prevention = EffectPrimitive::<Vocabulary>::PreventDamage {
        amount: None,
        subject: vec![Recipient::Seat(2), Recipient::Unit(31)],
        source: Some(7),
        kind: 4,
        rider: vec![11, 3],
    };
    let replacement = EffectPrimitive::<Vocabulary>::ReplaceDamage {
        amount: 6,
        recipient: Recipient::Unit(31),
        source: None,
        outcome: Recipient::Seat(2),
    };
    let parts = SpellParts::<Vocabulary> {
        active_zones: vec![3],
        additional_costs: Vec::new(),
        targets: vec![Recipient::Unit(31)],
        mode_choice: None,
        effects: vec![prevention.clone(), replacement.clone()],
        duration: Some(9),
    };
    let spec = AbilitySpec::from_ast(&AbilityAst::<Vocabulary>::SpellEffects(parts));
    assert_eq!(spec.effects, [prevention, replacement]);
    assert_eq!(spec.targets, [Recipient::Unit(31)]);
    assert_eq!(spec.duration, Some(9));
    assert_eq!(spec.active_zones, [3]);
}

#[test]
fn characteristic_operands_keep_absence_scaling_selection_and_riders() {
    use crate::characteristics::CharacteristicValues;
    let definitions = CharacteristicValues::<Vocabulary, _, 2>::new([None, Some(0)]);
    assert_eq!(
        definitions
            .entries()
            .map(|(key, value)| (key, *value))
            .collect::<Vec<_>>(),
        [(11, None), (29, Some(0))]
    );
    let effects = vec![
        EffectPrimitive::<Vocabulary>::ScaleCharacteristics {
            count: crate::effect::CountBasis::Measure(3),
            changes: CharacteristicValues::new([-2, 0]),
            selector: vec![Recipient::Unit(4), Recipient::Unit(3)],
        },
        EffectPrimitive::ScaleCharacteristics {
            count: crate::effect::CountBasis::SelectedObjects(vec![
                Recipient::Unit(7),
                Recipient::Unit(9),
            ]),
            changes: CharacteristicValues::new([2, 1]),
            selector: vec![Recipient::Unit(4)],
        },
        EffectPrimitive::ScaleCharacteristicsByCounters {
            changes: CharacteristicValues::new([0, 5]),
            counter: 7,
            selector: vec![Recipient::Unit(9)],
            count_source: 2,
        },
        EffectPrimitive::DefineCharacteristics { definitions },
        EffectPrimitive::SetBaseCharacteristics {
            value: [Some(0), None],
            recipient: Recipient::Unit(4),
        },
        EffectPrimitive::ModifyCharacteristicsOfSet {
            changes: CharacteristicValues::new([2, -3]),
            selection: vec![Recipient::Unit(3), Recipient::Unit(4)],
            scale_by_count: true,
            rider: vec![8, 1],
        },
    ];
    let spec = AbilitySpec::from_ast(&AbilityAst::<Vocabulary>::SpellEffects(SpellParts {
        active_zones: vec![3],
        additional_costs: Vec::new(),
        targets: Vec::new(),
        mode_choice: None,
        effects: effects.clone(),
        duration: Some(6),
    }));
    assert_eq!(spec.effects, effects);
    assert_eq!(spec.duration, Some(6));
}

#[test]
fn characteristic_vocabulary_can_supply_more_than_two_slots() {
    use crate::characteristics::CharacteristicValues;
    let effect = EffectPrimitive::<Vocabulary, 3>::ScaleCharacteristics {
        count: crate::effect::CountBasis::Measure(2),
        changes: CharacteristicValues::new([0, -1, 7]),
        selector: vec![Recipient::Unit(8)],
    };
    let EffectPrimitive::ScaleCharacteristics { changes, .. } = effect else {
        unreachable!();
    };
    assert_eq!(
        changes
            .entries()
            .map(|(key, value)| (key, *value))
            .collect::<Vec<_>>(),
        [(11, 0), (29, -1), (47, 7)]
    );
}

#[test]
fn counter_operands_preserve_quantities_recipient_order_and_distribution_choices() {
    object_counter_placement_preserves_optionality_quantity_and_subject();
    let uniform = EffectPrimitive::<Vocabulary>::PlaceCountersOnSet {
        counter: 3,
        amount: 2,
        selection: vec![Recipient::Unit(8), Recipient::Unit(2)],
    };
    assert_eq!(uniform.clone(), uniform);
    assert_ne!(
        uniform,
        EffectPrimitive::<Vocabulary>::PlaceCountersOnSet {
            counter: 3,
            amount: 1,
            selection: vec![Recipient::Unit(8), Recipient::Unit(2)]
        }
    );
    // The neutral authoring layer does not impose a counter registry, decide
    // whether an amount is legal, or deduplicate a game's recipient expression.
    for amount in [-2, 0, 3] {
        let effects = vec![
            EffectPrimitive::<Vocabulary>::ChangeObjectCounters {
                optional: true,
                counter: Some(11),
                amount: (amount, Some(31)),
                recipient: Recipient::Unit(8),
            },
            EffectPrimitive::<Vocabulary>::TransferCounters {
                donor: Recipient::Unit(4),
                recipient: Recipient::Unit(1),
                counter: 11,
                count: 2,
                optional: true,
            },
            EffectPrimitive::ApplyPlayerCounters {
                counter: 11,
                amount,
                recipients: vec![4, 1, 4],
            },
            EffectPrimitive::DistributeCounters {
                counter: 29,
                amount: (7, None),
            },
            EffectPrimitive::DistributeCounters {
                counter: 29,
                amount: (7, Some(0)),
            },
        ];
        let spec = AbilitySpec::from_ast(&AbilityAst::<Vocabulary>::SpellEffects(SpellParts {
            active_zones: vec![3],
            additional_costs: Vec::new(),
            targets: vec![Recipient::Unit(8), Recipient::Unit(5)],
            mode_choice: None,
            effects: effects.clone(),
            duration: Some(6),
        }));
        assert_eq!(spec.effects, effects);
        assert_eq!(spec.targets, [Recipient::Unit(8), Recipient::Unit(5)]);
        assert_eq!(spec.duration, Some(6));
    }
}

#[test]
fn movement_operands_preserve_selection_ownership_and_relation_policy() {
    // The game owns selection and destination-owner interpretation. Shared
    // normalization must not sort a selection or reinterpret a relation policy.
    for owner in [None, Some(4)] {
        let effects = vec![
            EffectPrimitive::<Vocabulary>::MoveTarget((37, owner)),
            EffectPrimitive::<Vocabulary>::MoveObjectSet {
                choice: crate::effect::ObjectSetChoice::All,
                selection: (
                    vec![Recipient::Unit(8), Recipient::Unit(3), Recipient::Unit(8)],
                    owner,
                ),
                destination: (47, Some(2)),
            },
            EffectPrimitive::MoveObjectSet {
                choice: crate::effect::ObjectSetChoice::One,
                selection: (vec![Recipient::Unit(8), Recipient::Unit(3)], owner),
                destination: (47, Some(2)),
            },
            EffectPrimitive::MoveAttachedObject {
                destination: (29, None),
                policy: (true, vec![11, 7, 11]),
            },
        ];
        let spec = AbilitySpec::from_ast(&AbilityAst::<Vocabulary>::SpellEffects(SpellParts {
            active_zones: vec![3],
            additional_costs: Vec::new(),
            targets: vec![Recipient::Unit(5)],
            mode_choice: None,
            effects: effects.clone(),
            duration: Some(6),
        }));
        assert_eq!(spec.effects, effects);
        assert_eq!(spec.targets, [Recipient::Unit(5)]);
        assert_eq!(spec.duration, Some(6));
    }
}

#[test]
fn source_and_captured_movement_preserve_game_identity_and_entry_policy() {
    use crate::effect::SourceMovement;
    let movement = SourceMovement {
        object: crate::effect::SourceMovementObject::Source,
        optional: false,
        followup: None,
        destination: (47, Some(2)),
    };
    let effects = vec![
        EffectPrimitive::<Vocabulary>::MoveSource(movement.clone()),
        EffectPrimitive::Optional {
            chooser: None,
            effects: vec![7],
        },
        EffectPrimitive::MoveSource(SourceMovement {
            object: crate::effect::SourceMovementObject::Source,
            optional: false,
            destination: (47, Some(2)),
            followup: Some(vec![19, 7, 19]),
        }),
        EffectPrimitive::MoveResolutionObject {
            object: Recipient::Unit(19),
            destination: (29, None),
            entry: (true, vec![11, 7, 11]),
        },
    ];
    let spec = AbilitySpec::from_ast(&AbilityAst::<Vocabulary>::SpellEffects(SpellParts {
        active_zones: vec![3],
        additional_costs: Vec::new(),
        targets: vec![Recipient::Unit(5)],
        mode_choice: None,
        effects: effects.clone(),
        duration: None,
    }));
    assert_eq!(spec.effects, effects);
    assert_eq!(spec.targets, [Recipient::Unit(5)]);
    assert_eq!(movement.destination, (47, Some(2)));
}

#[test]
fn stored_choice_shuffle_and_owner_change_preserve_game_leaves_and_order() {
    exclusive_designation_keeps_game_vocabulary_and_recipient_through_normalization();
    let effects = vec![
        EffectPrimitive::ChooseStoredInteger {
            timing: crate::effect::StoredIntegerTiming::Resolution,
            recipient: Recipient::Unit(31),
            slot: (7, 29),
            minimum: -5,
            maximum: 12,
            optional: true,
        },
        EffectPrimitive::ShuffleRegion {
            region: (Recipient::Seat(2), 91),
        },
        EffectPrimitive::ChangeResolutionObjectOwner {
            object: Recipient::Unit(31),
            owner: Recipient::Seat(3),
            required_region: Some(91),
        },
    ];
    let parts = SpellParts::<Vocabulary> {
        active_zones: vec![91],
        additional_costs: Vec::new(),
        targets: vec![Recipient::Unit(31)],
        mode_choice: None,
        effects: effects.clone(),
        duration: None,
    };
    let spec = AbilitySpec::from_ast(&AbilityAst::<Vocabulary>::SpellEffects(parts));
    assert_eq!(spec.effects, effects);
    assert_eq!(spec.targets, [Recipient::Unit(31)]);
    assert_eq!(spec.active_zones, [91]);
}

#[test]
fn designation_primitives_preserve_recipient_optionality_and_order() {
    let effects = vec![
        EffectPrimitive::AssignExclusiveDesignation {
            designation: 1,
            recipient: 2,
        },
        EffectPrimitive::AssignDesignation {
            designation: 3,
            recipient: 4,
            optional: true,
        },
        EffectPrimitive::RemoveDesignation {
            designation: 3,
            recipient: 4,
        },
    ];
    let spec = AbilitySpec::from_ast(&AbilityAst::<Vocabulary>::SpellEffects(SpellParts {
        active_zones: vec![3],
        additional_costs: Vec::new(),
        targets: Vec::new(),
        mode_choice: None,
        effects: effects.clone(),
        duration: None,
    }));
    assert_eq!(spec.effects, effects);
}

fn object_counter_placement_preserves_optionality_quantity_and_subject() {
    let all = EffectPrimitive::<Vocabulary>::ChangeObjectCounters {
        optional: false,
        counter: None,
        amount: (-1, None),
        recipient: Recipient::Unit(7),
    };
    let one = EffectPrimitive::<Vocabulary>::ChangeObjectCounters {
        optional: false,
        counter: Some(43),
        amount: (-1, None),
        recipient: Recipient::Unit(7),
    };
    assert_ne!(
        all, one,
        "all counter kinds are distinct from any named kind"
    );

    let effect = EffectPrimitive::<Vocabulary>::ChangeObjectCounters {
        optional: true,
        counter: Some(43),
        amount: (2, None),
        recipient: Recipient::Unit(7),
    };
    assert_ne!(
        effect,
        EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(43),
            amount: (2, None),
            recipient: Recipient::Unit(7),
        }
    );
    assert_ne!(
        effect,
        EffectPrimitive::ChangeObjectCounters {
            optional: true,
            counter: Some(43),
            amount: (2, None),
            recipient: Recipient::Unit(8),
        }
    );
    assert_ne!(
        effect,
        EffectPrimitive::ChangeObjectCounters {
            optional: true,
            counter: Some(43),
            amount: (1, None),
            recipient: Recipient::Unit(7),
        }
    );
}
