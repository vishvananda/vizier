//! A pure turn guard cannot recursively observe its own layer-four type change.
pub(super) fn permits(
    condition: &crate::PermanentSetCondition,
    contribution: &crate::StaticContribution,
    operation: &crate::StaticOperation,
) -> bool {
    matches!(
        operation,
        crate::StaticOperation::ChangeSelectedCardTypes { .. }
    ) && contribution.selector.object_relation == crate::StaticObjectRelation::Source
        && contribution.selector.permanent_types.is_empty()
        && contribution.selector.excluded_permanent_types.is_empty()
        && contribution.selector.subtypes.is_empty()
        && contribution.selector.supertype.is_none()
        && contribution.selector.color.is_none()
        && contribution.selector.with_counter.is_none()
        && condition.quantifier == crate::PermanentSetQuantifier::AnyPermanent
        && condition.predicate.source_controller_turn.is_some()
        && !condition.predicate.constrains_permanents()
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        PermanentSetCondition, PermanentSetPredicate, PermanentSetQuantifier,
        SourceControllerTurnScope, StaticContribution, StaticControllerScope, StaticObjectRelation,
        StaticOperation, StaticSelectorDefinition,
    };

    pub(crate) fn conditional_type_admission_requires_a_nonrecursive_turn_guard() {
        let mut condition = PermanentSetCondition {
            negated: false,
            quantifier: PermanentSetQuantifier::AnyPermanent,
            predicate: PermanentSetPredicate {
                source_controller_turn: Some(SourceControllerTurnScope::ActivePlayer),
                ..PermanentSetPredicate::default()
            },
        };
        let mut contribution = StaticContribution {
            program: crate::ProgramId::from_index(0),
            layer: Some(4),
            condition: None,
            selector: StaticSelectorDefinition {
                permanent_types: Vec::new(),
                excluded_permanent_types: Vec::new(),
                subtypes: Vec::new(),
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
        let operation = StaticOperation::ChangeSelectedCardTypes {
            card_types: [Some(crate::PermanentType::Creature), None, None, None],
            subtype: None,
            type_change: crate::CardTypeChangeMode::RetainExisting,
        };
        assert!(super::permits(&condition, &contribution, &operation));
        condition
            .predicate
            .card_types
            .push(crate::CardTypeId::from_index(0));
        assert!(!super::permits(&condition, &contribution, &operation));
        condition.predicate.card_types.clear();
        condition.predicate.source_controller_turn = None;
        assert!(!super::permits(&condition, &contribution, &operation));
        condition.predicate.source_controller_turn = Some(SourceControllerTurnScope::ActivePlayer);
        contribution
            .selector
            .permanent_types
            .push(crate::CardTypeId::from_index(0));
        assert!(!super::permits(&condition, &contribution, &operation));
        contribution.selector.permanent_types.clear();
        contribution.selector.object_relation = StaticObjectRelation::Any;
        assert!(!super::permits(&condition, &contribution, &operation));
    }
}
