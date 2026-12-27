//! Intrinsic attacker requirements are Magic combat characteristics.

use super::{
    CharacteristicError, CharacteristicRules, CurrentCharacteristics, MagicState,
    MatchingStaticContribution, derive_characteristics_shared, derive_without_static,
    matching_static_contributions, rule_contributions,
};
use crate::state::{
    EffectKind, GOAD_REQUIREMENT, ObjectReference, RuleQueryEffect, RuleQueryKind, TypedValue,
    duration_active,
};
use std::borrow::Cow;
use std::collections::BTreeSet;
use vizier_content_magic::{
    DefinitionCatalog, ProgramId, SelectionPredicateDefinition, StaticOperation,
    StaticSelectorDefinition, TargetPredicateInput, guards_static_ability,
};
use vizier_core::{ObjectId, PlayerId};

pub(crate) fn required_block_instances(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<usize, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            *operation == StaticOperation::MustBeBlockedIfAble
        })?
        .len(),
    )
}

/// The static requirements on a creature to attack or block (rules 508.1d,
/// 509.1c and 701.15).
#[derive(Default)]
pub(crate) struct CombatRequirements {
    /// The controllers of the sources that goad the creature.
    pub(crate) goaders: Vec<PlayerId>,
    /// The requirements to block in each combat.
    pub(crate) blocks: usize,
}

/// One pass over the contributions that match `object`. A guard that does not
/// hold states no requirement.
pub(crate) fn static_combat_requirements(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<CombatRequirements, CharacteristicError> {
    let mut requirements = CombatRequirements::default();
    let current = derive_characteristics_shared(state, catalog, rules, object)?;
    let mut query = super::CharacteristicQuery::reference(state, catalog, rules);
    for contribution in matching_static_contributions(state, catalog, rules, object, &current)? {
        let goads = contribution.operation == StaticOperation::Goaded;
        if !(goads || contribution.operation == StaticOperation::BlocksEachCombatIfAble)
            || !contribution.condition_holds(&mut query)?
            || !bound_holds(state, catalog, rules, (object, &current), &contribution)?
        {
            continue;
        }
        if goads {
            requirements.goaders.push(contribution.source_controller);
        } else {
            requirements.blocks += 1;
        }
    }
    Ok(requirements)
}

/// Takes from the selector a bound that compares with a value of every layer,
/// as "power less than this creature's power" does. Only a requirement on an
/// attack or a block takes it: its reader tests the bound, and no derivation
/// of characteristics asks for the value, which could need itself.
pub(super) fn deferred_bound(
    catalog: &DefinitionCatalog,
    program: ProgramId,
    selector: &mut Cow<'_, StaticSelectorDefinition>,
) -> Option<Box<SelectionPredicateDefinition>> {
    let measures_late = selector.predicate.as_deref().is_some_and(|definition| {
        definition.inputs.iter().any(|input| {
            matches!(input, TargetPredicateInput::Counted { program, .. }
                if catalog.program(*program).is_some_and(|program| !guards_static_ability(program)))
        })
    });
    let requirement = measures_late
        && catalog.static_operations(program).is_ok_and(|operations| {
            operations.iter().all(|operation| {
                *operation == StaticOperation::Goaded
                    || *operation == StaticOperation::BlocksEachCombatIfAble
            })
        });
    if requirement {
        selector.to_mut().predicate.take()
    } else {
        None
    }
}

fn bound_holds(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    (object, current): (ObjectId, &CurrentCharacteristics),
    contribution: &MatchingStaticContribution<'_>,
) -> Result<bool, CharacteristicError> {
    let Some(bound) = contribution.bound.as_deref() else {
        return Ok(true);
    };
    crate::game::static_predicate::selector_predicate_holds(
        state,
        catalog,
        rules,
        (object, current),
        (contribution.source, contribution.source_controller),
        bound,
    )
}

/// The players who goad the creature (rule 701.15a), by an effect or by a
/// static ability. The work is the active effects and one pass over the static
/// abilities that match it.
pub(crate) fn goaders(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<BTreeSet<PlayerId>, CharacteristicError> {
    let mut goaders = state
        .active_effects()
        .filter(|(_, effect)| {
            matches!(
                &effect.kind,
                EffectKind::Query(RuleQueryEffect {
                    kind: RuleQueryKind::Requirement,
                    query,
                    ..
                }) if *query == GOAD_REQUIREMENT
            ) && duration_active(state, &effect.duration)
                && effect.captured.as_slice() == [TypedValue::Object(ObjectReference::Live(object))]
        })
        .filter_map(|(_, effect)| effect.controller)
        .collect::<BTreeSet<_>>();
    goaders.extend(static_combat_requirements(state, catalog, rules, object)?.goaders);
    Ok(goaders)
}
