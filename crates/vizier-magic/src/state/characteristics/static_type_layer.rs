//! Apply static and resolved effects together in layer four.
use super::super::{
    CharacteristicError, CharacteristicQuery, CurrentCharacteristics, MatchingStaticContribution,
    effect_application::CharacteristicEffectApplication, layer_order::ApplicableEffectPart,
    matching_static_contributions_for_scope, static_matching::MatchingScope,
};
use super::{Phase, apply_one};
use crate::state::ContinuousLayer;
use vizier_content_magic::StaticOperation;
use vizier_core::ObjectId;

#[path = "static_type_dependency.rs"]
mod dependency;

#[derive(Default)]
pub(super) struct Continuations<'a> {
    pub(super) land_colors: Vec<MatchingStaticContribution<'a>>,
    /// Base values of layer 7b for the objects that a type change chose
    /// here (rule 613.6).
    pub(super) locked_bases: Vec<MatchingStaticContribution<'a>>,
    ability_removals: Vec<MatchingStaticContribution<'a>>,
}

impl<'a> Continuations<'a> {
    pub(super) fn bind_ability_removals(
        &mut self,
        contributions: &mut Vec<MatchingStaticContribution<'a>>,
    ) {
        contributions.retain(|contribution| {
            !lingering_removal(contribution) && !self.ability_removals.contains(contribution)
        });
        if !self.ability_removals.is_empty() {
            contributions.append(&mut self.ability_removals);
            contributions.sort_by_key(MatchingStaticContribution::order_key);
        }
    }
}

fn lingering_removal(contribution: &MatchingStaticContribution<'_>) -> bool {
    matches!(
        contribution.operation,
        StaticOperation::RemoveAllAbilities {
            continues_until_end_of_turn_after_source_leaves: true,
        }
    )
}

pub(in crate::state::characteristics) use vizier_content_magic::changes_types as is_type_operation;

fn resolved_types<'a, 'b>(
    effects: &'a [ApplicableEffectPart<'b>],
) -> &'a [ApplicableEffectPart<'b>] {
    let start = effects.partition_point(|effect| effect.layer < ContinuousLayer::Type);
    let end = effects.partition_point(|effect| effect.layer <= ContinuousLayer::Type);
    &effects[start..end]
}

pub(super) fn apply_resolved(
    query: &CharacteristicQuery<'_>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    effects: &[ApplicableEffectPart<'_>],
) -> Result<(), CharacteristicError> {
    let resolved = resolved_types(effects);
    let mut record = super::super::perpetual_layers::Pending::types(query.state, object);
    let application = effect_application(query, object);
    for effect in resolved {
        let time = Some(effect.timestamp);
        record.apply_before(ContinuousLayer::Type, time, query.catalog, current);
        application.apply_one(effect, current, None)?;
    }
    record.apply_before(ContinuousLayer::Type, None, query.catalog, current);
    if !resolved.is_empty() {
        super::super::land_types::grant_basic_land_mana(query.catalog, query.rules, current);
    }
    Ok(())
}

fn effect_application<'a>(
    query: &CharacteristicQuery<'a>,
    object: ObjectId,
) -> CharacteristicEffectApplication<'a> {
    CharacteristicEffectApplication {
        state: query.state,
        catalog: query.catalog,
        rules: query.rules,
        object,
    }
}

pub(super) fn apply<'a>(
    query: &mut CharacteristicQuery<'a>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    scope: MatchingScope,
    mut contributions: Vec<MatchingStaticContribution<'a>>,
    continuations: &mut Continuations<'a>,
    effects: &[ApplicableEffectPart<'_>],
) -> Result<Vec<MatchingStaticContribution<'a>>, CharacteristicError> {
    let mut applied = Vec::new();
    // What the waiting changes do to the present types, and which of the
    // contributions have applied. Both hold until the object changes, so a
    // change that leaves it as it was costs no new match of the sources.
    let mut trials = None;
    let mut done = vec![false; contributions.len()];
    let mut cursor = 0;
    // Preserve the resolved parts' existing dependency order as we insert
    // matching static effects at their timestamps.
    let application = effect_application(query, object);
    let mut resolved = resolved_types(effects);
    let mut record = super::super::perpetual_layers::Pending::types(query.state, object);
    loop {
        while cursor < contributions.len()
            && (done[cursor] || !is_type_operation(&contributions[cursor].operation))
        {
            cursor += 1;
        }
        let next = (cursor < contributions.len()).then_some(cursor);
        let before = current.clone();
        let waiting = resolved.len();
        let time = resolved
            .first()
            .map(|effect| effect.timestamp)
            .into_iter()
            .chain(next.map(|index| contributions[index].timestamp))
            .min();
        let recorded = record.apply_before(ContinuousLayer::Type, time, query.catalog, current);
        let next = match next {
            Some(index)
                if !recorded
                    && resolved.first().is_none_or(|effect| {
                        effect.timestamp >= contributions[index].timestamp
                    }) =>
            {
                let pending = Pending {
                    contributions: &contributions,
                    done: &done,
                    resolved,
                };
                Some(dependency::first(
                    query,
                    object,
                    current,
                    scope,
                    &pending,
                    &mut trials,
                    index,
                )?)
            }
            Some(_) | None => None,
        };
        if recorded {
            // The record changed the types, so the selectors read them again.
        } else if let Some(Change::Resolved(last)) = next {
            // The resolved parts keep their order, so each one up to the
            // part that the static change depends on applies now.
            let (now, rest) = resolved.split_at(last + 1);
            application.apply(now, current, None)?;
            resolved = rest;
        } else if let Some((effect, rest)) = resolved.split_first()
            && next.is_none()
        {
            application.apply_one(effect, current, None)?;
            resolved = rest;
        } else if let Some(Change::Static(index)) = next {
            let contribution = contributions[index].clone();
            apply_static(
                query,
                object,
                current,
                &contribution,
                &contributions,
                continuations,
            )?;
            done[index] = true;
            let at = applied.partition_point(|earlier: &MatchingStaticContribution<'_>| {
                earlier.order_key() <= contribution.order_key()
            });
            applied.insert(at, contribution);
        } else {
            super::super::land_types::grant_basic_land_mana(query.catalog, query.rules, current);
            return Ok(contributions);
        }
        if resolved.len() != waiting {
            trials = None;
        }
        // Either kind of type change can make another selector eligible.
        if *current != before {
            trials = None;
            contributions = matching_static_contributions_for_scope(
                query.state,
                query.catalog,
                query.rules,
                object,
                current,
                scope,
            )?;
            done = contributions
                .iter()
                .map(|contribution| was_applied(&applied, contribution))
                .collect();
            cursor = 0;
        }
    }
}

/// Whether `contribution` is among the applied ones, which are kept in the
/// order of their keys.
fn was_applied(
    applied: &[MatchingStaticContribution<'_>],
    contribution: &MatchingStaticContribution<'_>,
) -> bool {
    let key = contribution.order_key();
    let start = applied.partition_point(|earlier| earlier.order_key() < key);
    applied[start..]
        .iter()
        .take_while(|earlier| earlier.order_key() == key)
        .any(|earlier| earlier == contribution)
}

/// A change of this layer that applies before the others that wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Change {
    /// The static contribution at this position.
    Static(usize),
    /// The resolved parts up to this position.
    Resolved(usize),
}

/// The changes of this layer that wait.
pub(super) struct Pending<'p, 'a, 'e> {
    pub(super) contributions: &'p [MatchingStaticContribution<'a>],
    /// Whether the contribution at the same position has applied.
    pub(super) done: &'p [bool],
    pub(super) resolved: &'p [ApplicableEffectPart<'e>],
}

pub(super) fn apply_static<'a>(
    query: &mut CharacteristicQuery<'a>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    contribution: &MatchingStaticContribution<'a>,
    contributions: &[MatchingStaticContribution<'a>],
    continuations: &mut Continuations<'a>,
) -> Result<(), CharacteristicError> {
    if !contribution.condition_holds(query)? {
        return Ok(());
    }
    apply_one(query, object, current, Phase::LandType, contribution)?;
    if apply_one(query, object, current, Phase::Animation, contribution)? {
        match &contribution.operation {
            StaticOperation::AnimateBasicLand { color: Some(_), .. } => {
                continuations.land_colors.push(contribution.clone());
            }
            StaticOperation::AnimateNoncreatureArtifactManaValue {
                continues_until_end_of_turn_after_source_leaves: true,
            } => {
                continuations.locked_bases.push(contribution.clone());
                // The layer-4 selection continues through ability removal
                // after the selected artifact becomes a creature.
                continuations.ability_removals.extend(
                    contributions
                        .iter()
                        .filter(|removal| {
                            removal.source == contribution.source && lingering_removal(removal)
                        })
                        .cloned(),
                );
            }
            _ => {}
        }
    }
    // The base value of the same ability, and its removal of abilities, apply
    // to this object even when the type change takes it out of the described
    // set (rule 613.6).
    for base in contributions {
        if matches!(
            base.operation,
            StaticOperation::RemoveAllAbilities {
                continues_until_end_of_turn_after_source_leaves: false,
            }
        ) && base.source == contribution.source
            && base.source_ability == contribution.source_ability
            && !continuations.ability_removals.contains(base)
        {
            continuations.ability_removals.push(base.clone());
        }
        if matches!(
            base.operation,
            StaticOperation::SetBasePowerToughnessToManaValue
                | StaticOperation::SetBasePowerToughnessToCounterCount { .. }
        ) && base.source == contribution.source
            && base.source_ability == contribution.source_ability
            && !continuations.locked_bases.contains(base)
        {
            continuations.locked_bases.push(base.clone());
        }
    }
    Ok(())
}
