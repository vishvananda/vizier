use super::*;

pub(crate) fn descend_counts_round_trip_with_distinct_tags_and_reject_bad_predicates() {
    let mut encodings = Vec::new();
    for quantifier in [
        PermanentSetQuantifier::SourceControllerHandEmpty,
        PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(4),
        PermanentSetQuantifier::SourceControllerGraveyardCardTypesAtLeast(4),
        PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(4),
        PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(8),
    ] {
        let condition = PermanentSetCondition {
            quantifier,
            predicate: PermanentSetPredicate::default(),
            negated: false,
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
        program: crate::ProgramId::from_index(0),
        layer: None,
        condition: None,
        selector: StaticSelectorDefinition {
            permanent_types: vec![],
            excluded_permanent_types: vec![],
            subtypes: vec![],
            supertype: None,
            color: None,
            color_negated: false,
            controller: StaticControllerScope::Any,
            tapped: None,
            source_tapped: None,
            with_counter: None,
            attacking: false,
            blocking: false,
            object_relation: StaticObjectRelation::Source,
        },
    };
    let restriction = StaticOperation::CantBeBlockedByMoreThanOne;
    let creature = crate::CardTypeId::from_index(2);
    let artifact = crate::CardTypeId::from_index(3);
    assert!(super::permits_graveyard_blocker_limit(
        &condition,
        &contribution,
        &restriction,
        Some(creature)
    ));
    contribution.selector.permanent_types = vec![creature];
    assert!(super::permits_graveyard_blocker_limit(
        &condition,
        &contribution,
        &restriction,
        Some(creature)
    ));
    assert!(!super::permits_graveyard_blocker_limit(
        &condition,
        &contribution,
        &restriction,
        None
    ));
    contribution.selector.permanent_types = vec![artifact];
    assert!(!super::permits_graveyard_blocker_limit(
        &condition,
        &contribution,
        &restriction,
        Some(creature)
    ));
    contribution.selector.permanent_types = vec![creature, artifact];
    assert!(!super::permits_graveyard_blocker_limit(
        &condition,
        &contribution,
        &restriction,
        Some(creature)
    ));
    contribution.selector.permanent_types.clear();
    contribution.selector.object_relation = StaticObjectRelation::Any;
    assert!(!super::permits_graveyard_blocker_limit(
        &condition,
        &contribution,
        &restriction,
        Some(creature)
    ));
    contribution.selector.object_relation = StaticObjectRelation::Source;
    contribution.selector.attacking = true;
    assert!(!super::permits_graveyard_blocker_limit(
        &condition,
        &contribution,
        &restriction,
        Some(creature)
    ));
    contribution.selector.attacking = false;
    condition.negated = true;
    assert!(!super::permits_graveyard_blocker_limit(
        &condition,
        &contribution,
        &restriction,
        Some(creature)
    ));
    condition.negated = false;
    condition.quantifier = PermanentSetQuantifier::AnyPermanent;
    assert!(!super::permits_graveyard_blocker_limit(
        &condition,
        &contribution,
        &restriction,
        Some(creature)
    ));
}
