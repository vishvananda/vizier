//! Lock the selected casting form before computing and announcing X.
use super::command::{faulted, rejected};
use super::{
    CommandRejection, MagicCommandMeta, MagicEngine, MagicOutcome, PendingVariable,
    PendingVariableDecision, in_flight::InFlightSubject,
};
use crate::state::StackChoices;

pub(super) fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
    choices: StackChoices,
) -> MagicOutcome {
    let range = if choices.casualty_paid.is_paid()
        && super::casualty_variable::is_variable(engine, subject)
    {
        super::casualty_variable::variable_range(engine, meta.player, subject)
    } else if super::casting_form::selected_cost(engine, subject, &choices).is_some() {
        super::casting_form::variable_range(engine, subject, meta.player, &choices)
    } else {
        engine.payable_variable_range(meta.player, subject)
    };
    let mut variable = match range {
        Ok(Some(value)) => value,
        Ok(None) => return rejected(CommandRejection::CannotPay),
        Err(error) => return faulted(error),
    };
    if variable.id == crate::state::VariableId(0)
        && let Some(maximum) = selected_target_maximum(engine, subject, &choices)
    {
        let Some(limited) = limit_to_targets(variable, maximum) else {
            return rejected(CommandRejection::NoLegalTargets);
        };
        variable = limited;
    }
    let variables = vec![variable];
    let transition = engine
        .in_flight
        .as_mut()
        .expect("mode transaction")
        .begin_variables(variables.clone(), choices);
    match transition {
        Ok(()) => {
            let current = engine.in_flight.as_ref().expect("variable transaction");
            MagicOutcome::SuspendedVariables(PendingVariableDecision {
                id: current.decision,
                player: meta.player,
                authority: engine
                    .decision_authority(meta.player)
                    .expect("validated decision subject"),
                spell: subject.object(),
                expected_revision: current.decision_revision,
                variables,
            })
        }
        Err(error) => faulted(error),
    }
}

/// Bound X only after choosing the mode whose one distinct target group
/// explicitly says it equals X. A predicate with inputs may itself depend on
/// X, so its candidates before X is chosen do not establish a bound.
fn selected_target_maximum(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<i64> {
    if choices.variables.contains_key(&crate::state::VariableId(0)) {
        return None;
    }
    let [selected] = choices.modes.as_slice() else {
        return None;
    };
    let mode = engine
        .ability_for_subject(subject)?
        .announcement_mode_choice()?
        .modes
        .iter()
        .find(|mode| mode.ordinal == selected.0)?;
    let [group] = mode.targets.as_slice() else {
        return None;
    };
    if !independent_exact_x_group(group) {
        return None;
    }
    let maximum = i64::from(group.maximum);
    let offers = engine.legal_target_groups_for_subject_with_choices(subject, choices);
    let candidates = offers
        .iter()
        .find(|offer| offer.id == 1)
        .map_or(0, |offer| {
            i64::try_from(offer.legal_targets.len()).unwrap_or(i64::MAX)
        });
    Some(maximum.min(candidates))
}

fn independent_exact_x_group(group: &vizier_content_magic::TargetGroupDefinition) -> bool {
    use vizier_content_magic::{
        TargetObjectDomain, TargetPredicate, TargetPredicateInput, TargetRelation,
    };

    if !group.distinct
        || !super::query_target_relations::stated(&group.predicate).any(|relation| {
            matches!(
                relation,
                TargetRelation::ExactCount(TargetPredicateInput::ChosenX)
            )
        })
    {
        return false;
    }
    match group.predicate.individual() {
        TargetPredicate::PermanentTypes(_) => true,
        TargetPredicate::ObjectMatching {
            domain: TargetObjectDomain::Permanent,
            inputs,
            ..
        } => inputs.is_empty(),
        _ => false,
    }
}

/// Preserve an exact payable domain, including the case in which no value
/// remains, instead of turning an empty filtered list into an interval.
fn limit_to_targets(mut variable: PendingVariable, maximum: i64) -> Option<PendingVariable> {
    if variable.allowed_values.is_empty() {
        variable.maximum = variable.maximum.min(crate::state::GameInt::new(maximum));
        return variable.valid_domain().then_some(variable);
    }
    variable
        .allowed_values
        .retain(|value| value.get() <= maximum);
    PendingVariable::from_sorted_values(variable.id, variable.allowed_values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{GameInt, VariableId};
    use vizier_content_magic::{
        TargetChooser, TargetGroupDefinition, TargetPredicate, TargetPredicateInput, TargetRelation,
    };

    #[test]
    fn only_a_distinct_exact_x_group_uses_a_target_bound() {
        let mut group = TargetGroupDefinition {
            maximum_source_counter: None,
            minimum: 0,
            maximum: 10,
            predicate: TargetPredicate::Related {
                relation: TargetRelation::ExactCount(TargetPredicateInput::ChosenX),
                inner: Box::new(TargetPredicate::PermanentTypes(Vec::new())),
            },
            distinct: true,
            chooser: TargetChooser::AbilityController,
        };
        assert!(independent_exact_x_group(&group));
        group.distinct = false;
        assert!(!independent_exact_x_group(&group));
        group.distinct = true;
        group.predicate = TargetPredicate::Player;
        assert!(!independent_exact_x_group(&group));
    }

    #[test]
    fn target_bound_preserves_zero_and_rejects_an_empty_payable_domain() {
        let interval = PendingVariable::interval(VariableId(0), GameInt::new(0), GameInt::new(5));
        let zero = limit_to_targets(interval.clone(), 0).unwrap();
        assert!(zero.contains(GameInt::new(0)));
        assert!(!zero.contains(GameInt::new(1)));
        let limited = limit_to_targets(interval, 2).unwrap();
        assert!(limited.contains(GameInt::new(2)));
        assert!(!limited.contains(GameInt::new(3)));

        let exact = PendingVariable::from_sorted_values(
            VariableId(0),
            vec![GameInt::new(2), GameInt::new(4)],
        )
        .unwrap();
        assert!(limit_to_targets(exact.clone(), 1).is_none());
        let limited = limit_to_targets(exact, 3).unwrap();
        assert_eq!(limited.allowed_values, vec![GameInt::new(2)]);
        assert!(!limited.contains(GameInt::new(3)));
    }
}
