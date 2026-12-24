use super::*;

pub(crate) fn descend_counts_round_trip_with_distinct_tags_and_reject_bad_predicates() {
    let mut encodings = Vec::new();
    for (quantifier, negated) in [
        (PermanentSetQuantifier::SourceControllerHandEmpty, false),
        (
            PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(4),
            false,
        ),
        (
            PermanentSetQuantifier::SourceControllerGraveyardCardTypesAtLeast(4),
            false,
        ),
        (
            PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(4),
            false,
        ),
        (
            PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(8),
            false,
        ),
        (
            PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(1),
            true,
        ),
        (
            PermanentSetQuantifier::SourceControllerGraveyardCardTypesAtLeast(4),
            true,
        ),
        (
            PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(8),
            true,
        ),
    ] {
        let condition = PermanentSetCondition {
            quantifier,
            predicate: PermanentSetPredicate::default(),
            negated,
        };
        let mut encoder = Encoder::default();
        encode(&mut encoder, &condition).unwrap();
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode(&mut decoder, true).unwrap(), condition);
        decoder.finish().unwrap();
        assert!(!encodings.contains(&bytes));
        encodings.push(bytes);
    }
    for predicate in [
        PermanentSetPredicate {
            nontoken: true,
            ..Default::default()
        },
        PermanentSetPredicate {
            controller: Some(PermanentSetController::SourceController),
            ..Default::default()
        },
    ] {
        let condition = PermanentSetCondition {
            quantifier: PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(
                4,
            ),
            predicate,
            negated: false,
        };
        let mut encoder = Encoder::default();
        encode(&mut encoder, &condition).unwrap();
        assert!(decode(&mut Decoder::new(&encoder.finish()).unwrap(), true).is_err());
    }
}

#[test]
fn guarded_blocker_limit_requires_unambiguous_source_and_graveyard_condition() {
    use crate::{
        StaticContribution, StaticControllerScope, StaticObjectRelation, StaticOperation,
        StaticSelectorDefinition,
    };
    let mut condition = PermanentSetCondition {
        quantifier: PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(8),
        predicate: PermanentSetPredicate::default(),
        negated: false,
    };
    let mut contribution = StaticContribution {
        value: None,
        program: crate::ProgramId::from_index(0),
        layer: None,
        condition: None,
        selector: StaticSelectorDefinition {
            permanent_types: vec![],
            type_match: crate::StaticTypeMatch::Any,
            excluded_permanent_types: vec![],
            subtypes: vec![],
            supertype: None,
            color: None,
            color_negated: false,
            controller: StaticControllerScope::Any,
            tapped: None,
            source_tapped: None,
            object_filter: None,
            predicate: None,
            attacking: false,
            blocking: false,
            object_relation: StaticObjectRelation::Source,
        },
    };
    let restriction = StaticOperation::CantBeBlockedByMoreThanOne;
    let creature = crate::CardTypeId::from_index(2);
    let artifact = crate::CardTypeId::from_index(3);
    assert!(super::combat::permits(
        &condition,
        &contribution,
        &restriction,
        Some(creature)
    ));
    contribution.selector.permanent_types = vec![creature];
    assert!(super::combat::permits(
        &condition,
        &contribution,
        &restriction,
        Some(creature)
    ));
    assert!(!super::combat::permits(
        &condition,
        &contribution,
        &restriction,
        None
    ));
    contribution.selector.permanent_types = vec![artifact];
    assert!(!super::combat::permits(
        &condition,
        &contribution,
        &restriction,
        Some(creature)
    ));
    contribution.selector.permanent_types = vec![creature, artifact];
    assert!(!super::combat::permits(
        &condition,
        &contribution,
        &restriction,
        Some(creature)
    ));
    contribution.selector.permanent_types.clear();
    contribution.selector.object_relation = StaticObjectRelation::Any;
    assert!(!super::combat::permits(
        &condition,
        &contribution,
        &restriction,
        Some(creature)
    ));
    contribution.selector.object_relation = StaticObjectRelation::Source;
    contribution.selector.attacking = true;
    assert!(!super::combat::permits(
        &condition,
        &contribution,
        &restriction,
        Some(creature)
    ));
    contribution.selector.attacking = false;
    condition.negated = true;
    assert!(!super::combat::permits(
        &condition,
        &contribution,
        &restriction,
        Some(creature)
    ));
    condition.negated = false;
    condition.quantifier = PermanentSetQuantifier::AnyPermanent;
    assert!(!super::combat::permits(
        &condition,
        &contribution,
        &restriction,
        Some(creature)
    ));
}

#[test]
fn graveyard_filters_use_only_linked_card_types_or_one_subtype() {
    let mut condition = PermanentSetCondition {
        quantifier: PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(2),
        predicate: PermanentSetPredicate {
            card_types: vec![
                crate::CardTypeId::from_index(1),
                crate::CardTypeId::from_index(2),
            ],
            ..Default::default()
        },
        negated: true,
    };
    let decode_filter = |condition: &PermanentSetCondition| {
        let mut encoder = Encoder::default();
        encode(&mut encoder, condition).unwrap();
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).unwrap();
        decode(&mut decoder, true)
    };
    assert_eq!(decode_filter(&condition).unwrap(), condition);
    condition
        .predicate
        .required_subtypes
        .push(crate::SubtypeId::from_index(1));
    assert!(decode_filter(&condition).is_err());
    condition.predicate.card_types.clear();
    assert_eq!(decode_filter(&condition).unwrap(), condition);
    condition.predicate.controller = Some(PermanentSetController::SourceController);
    assert!(decode_filter(&condition).is_err());
    condition.predicate.controller = None;
    condition.quantifier = PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(0);
    assert!(decode_filter(&condition).is_err());
}

/// A group attack charge holds its condition as a guard program, which the
/// engine asks at each declaration.
#[test]
fn a_guard_program_can_hold_a_group_attack_charge() {
    use crate::{
        StaticContribution, StaticControllerScope, StaticObjectRelation, StaticOperation,
        StaticSelectorDefinition,
    };
    let condition = PermanentSetCondition {
        quantifier: PermanentSetQuantifier::Program(crate::ProgramId::from_index(1)),
        predicate: PermanentSetPredicate::default(),
        negated: false,
    };
    let contribution = StaticContribution {
        value: None,
        program: crate::ProgramId::from_index(0),
        layer: None,
        condition: None,
        selector: StaticSelectorDefinition {
            permanent_types: vec![crate::CardTypeId::from_index(2)],
            type_match: crate::StaticTypeMatch::Any,
            excluded_permanent_types: vec![],
            subtypes: vec![],
            supertype: None,
            color: None,
            color_negated: false,
            controller: StaticControllerScope::Any,
            tapped: None,
            source_tapped: None,
            object_filter: None,
            predicate: None,
            attacking: false,
            blocking: false,
            object_relation: StaticObjectRelation::Any,
        },
    };
    assert!(super::combat::permits(
        &condition,
        &contribution,
        &StaticOperation::CantAttackSourceControllerUnlessPaid {
            generic_cost: 1,
            player: true,
            planeswalkers: false,
        },
        Some(crate::CardTypeId::from_index(2))
    ));
}
