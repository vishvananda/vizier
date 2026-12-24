//! A guard that reads only the turn or the source's counters observes no
//! characteristic, so it can guard a change of any layer (rule 613.1).
pub(super) fn permits(
    condition: &crate::PermanentSetCondition,
    contribution: &crate::StaticContribution,
    operation: &crate::StaticOperation,
) -> bool {
    let turn = condition.quantifier == crate::PermanentSetQuantifier::AnyPermanent
        && condition.predicate.source_controller_turn.is_some()
        && !condition.predicate.constrains_permanents();
    let source_counters = matches!(
        condition.quantifier,
        crate::PermanentSetQuantifier::SourceCounterCountAtLeast { .. }
            | crate::PermanentSetQuantifier::SourceCounterCountExact { .. }
    ) && condition.predicate == crate::PermanentSetPredicate::default()
        && !condition.negated
        && matches!(
            operation,
            crate::StaticOperation::ChangeSelectedCardTypes {
                type_change: crate::CardTypeChangeMode::RetainExisting,
                ..
            } | crate::StaticOperation::SetConstantBasePowerToughness { .. }
        );
    // "This creature" also names a card type, so only a change that keeps
    // the source's card types leaves that selection as it was.
    let keeps_selection = contribution.selector.permanent_types.is_empty()
        || !matches!(
            operation,
            crate::StaticOperation::ChangeSelectedCardTypes { card_types, .. }
                if card_types.iter().any(Option::is_some)
        );
    matches!(
        operation,
        crate::StaticOperation::ChangeSelectedCardTypes { .. }
            | crate::StaticOperation::SetConstantBasePowerToughness { .. }
    ) && contribution.selector.object_relation == crate::StaticObjectRelation::Source
        && keeps_selection
        && contribution.selector.excluded_permanent_types.is_empty()
        && contribution.selector.subtypes.is_empty()
        && contribution.selector.supertype.is_none()
        && contribution.selector.color.is_none()
        && contribution.selector.object_filter.is_none()
        && contribution.selector.predicate.is_none()
        && (turn || source_counters)
        || turn && adds_subtype_only(operation)
}

/// A subtype added beside the existing types takes nothing from a recipient,
/// so a turn guard can hold it for a group of permanents.
fn adds_subtype_only(operation: &crate::StaticOperation) -> bool {
    matches!(
        operation,
        crate::StaticOperation::ChangeSelectedCardTypes {
            card_types: [None, None, None, None],
            subtype: Some(_),
            type_change: crate::CardTypeChangeMode::RetainExisting,
        }
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        PermanentSetCondition, PermanentSetPredicate, PermanentSetQuantifier,
        SourceControllerTurnScope, StaticContribution, StaticControllerScope, StaticObjectRelation,
        StaticOperation, StaticSelectorDefinition,
    };

    pub(crate) fn conditional_type_admission_requires_a_nonrecursive_guard() {
        let mut condition = PermanentSetCondition {
            negated: false,
            quantifier: PermanentSetQuantifier::AnyPermanent,
            predicate: PermanentSetPredicate {
                source_controller_turn: Some(SourceControllerTurnScope::ActivePlayer),
                ..PermanentSetPredicate::default()
            },
        };
        let mut contribution = StaticContribution {
            value: None,
            program: crate::ProgramId::from_index(0),
            layer: Some(4),
            condition: None,
            selector: StaticSelectorDefinition {
                permanent_types: Vec::new(),
                type_match: crate::StaticTypeMatch::Any,
                excluded_permanent_types: Vec::new(),
                subtypes: Vec::new(),
                supertype: None,
                color: None,
                color_negated: false,
                controller: StaticControllerScope::Any,
                tapped: None,
                source_tapped: None,
                object_filter: None,
                attacking: false,
                blocking: false,
                object_relation: StaticObjectRelation::Source,
                predicate: None,
            },
        };
        let operation = StaticOperation::ChangeSelectedCardTypes {
            card_types: [Some(crate::PermanentType::Creature), None, None, None],
            subtype: None,
            type_change: crate::CardTypeChangeMode::RetainExisting,
        };
        assert!(super::permits(&condition, &contribution, &operation));
        let base = StaticOperation::SetConstantBasePowerToughness {
            power: 4,
            toughness: 2,
        };
        assert!(super::permits(&condition, &contribution, &base));
        condition
            .predicate
            .card_types
            .push(crate::CardTypeId::from_index(0));
        assert!(!super::permits(&condition, &contribution, &operation));
        assert!(!super::permits(&condition, &contribution, &base));
        condition.predicate.card_types.clear();
        condition.predicate.source_controller_turn = None;
        assert!(!super::permits(&condition, &contribution, &operation));
        condition.quantifier = PermanentSetQuantifier::SourceCounterCountAtLeast {
            counter: crate::CounterKind::Fire,
            count: 3,
        };
        assert!(super::permits(&condition, &contribution, &operation));
        condition.predicate.source_controller_turn = Some(SourceControllerTurnScope::ActivePlayer);
        assert!(!super::permits(&condition, &contribution, &operation));
        condition.quantifier = PermanentSetQuantifier::AnyPermanent;
        contribution
            .selector
            .permanent_types
            .push(crate::CardTypeId::from_index(0));
        assert!(!super::permits(&condition, &contribution, &operation));
        let subtype = StaticOperation::ChangeSelectedCardTypes {
            card_types: [None, None, None, None],
            subtype: Some("Knight"),
            type_change: crate::CardTypeChangeMode::RetainExisting,
        };
        condition.predicate.source_controller_turn = Some(SourceControllerTurnScope::ActivePlayer);
        assert!(super::permits(&condition, &contribution, &subtype));
        contribution.selector.permanent_types.clear();
        contribution.selector.object_relation = StaticObjectRelation::Any;
        assert!(!super::permits(&condition, &contribution, &operation));
    }
}
