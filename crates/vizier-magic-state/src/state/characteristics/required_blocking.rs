//! Intrinsic attacker requirements are Magic combat characteristics.

use super::{
    CharacteristicError, CharacteristicRules, CurrentCharacteristics, MagicState,
    MatchingStaticContribution, derive_characteristics_shared, derive_without_static,
    matching_static_contributions, rule_contributions,
};
use crate::state::room_doors::candidate_ability_ids;
use crate::state::{
    EffectKind, EffectState, GOAD_REQUIREMENT, GameInstanceId, ObjectReference, ObjectRole,
    RuleQueryEffect, RuleQueryKind, StaticContributionSourceScope, TypedValue, duration_active,
};
use std::borrow::Cow;
use std::collections::BTreeSet;
use vizier_content_magic::{
    DefinitionCatalog, ProgramId, SelectionPredicateDefinition, StaticOperation,
    StaticSelectorDefinition, TargetPredicateInput, guards_static_ability,
};
use vizier_core::{ObjectId, PlayerId};

pub fn required_block_instances(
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
pub struct CombatRequirements {
    /// The controllers of the sources that goad the creature.
    pub goaders: Vec<PlayerId>,
    /// The requirements to block in each combat.
    pub blocks: usize,
}

/// One pass over the contributions that match `object`. A guard that does not
/// hold states no requirement.
pub fn static_combat_requirements(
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
    let Some(host) = rules.rule_host() else {
        return Err(CharacteristicError::ConditionProgram);
    };
    host.selector_predicate_holds(
        state,
        catalog,
        rules,
        (object, current),
        (contribution.source, contribution.source_controller),
        bound,
    )
}

/// Whether any creature of the game can be goaded now: an effect goads one, or
/// a permanent that supplies static contributions states a goad. The work is
/// the active effects and the static sources, and derives nothing.
pub fn may_be_goaded(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    game: GameInstanceId,
) -> Result<bool, CharacteristicError> {
    let Some(host) = rules.rule_host().filter(|host| host.has_goaders()) else {
        return Ok(false);
    };
    if state.active_effects().any(|(_, effect)| goads(effect)) {
        return Ok(true);
    }
    for source in state.static_contribution_source_candidates(
        game,
        catalog,
        rules,
        StaticContributionSourceScope::All,
    )? {
        let Some(object) = state.objects().get(source) else {
            continue;
        };
        match &object.role {
            ObjectRole::Permanent(_) => {
                let abilities = candidate_ability_ids(object, catalog, rules)?;
                if abilities.iter().any(|ability| host.states_goad(*ability)) {
                    return Ok(true);
                }
            }
            // An emblem keeps abilities that no card states.
            ObjectRole::Emblem { .. } => return Ok(true),
            ObjectRole::ZoneCard
            | ObjectRole::Spell(_)
            | ObjectRole::StackAbility(_)
            | ObjectRole::InherentAbility(_) => {}
        }
    }
    state.static_abilities_may_be_granted(game, catalog, rules)
}

fn goads(effect: &EffectState) -> bool {
    matches!(
        &effect.kind,
        EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Requirement,
            query,
            ..
        }) if *query == GOAD_REQUIREMENT
    )
}

/// The players who goad the creature (rule 701.15a), by an effect or by a
/// static ability. The work is the active effects and one pass over the static
/// abilities that match it.
pub fn goaders(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<BTreeSet<PlayerId>, CharacteristicError> {
    let mut goaders = state
        .active_effects()
        .filter(|(_, effect)| {
            goads(effect)
                && duration_active(state, &effect.duration)
                && effect.captured.as_slice() == [TypedValue::Object(ObjectReference::Live(object))]
        })
        .filter_map(|(_, effect)| effect.controller)
        .collect::<BTreeSet<_>>();
    goaders.extend(static_combat_requirements(state, catalog, rules, object)?.goaders);
    Ok(goaders)
}
