//! Apply static and resolved effects together in layer four.
use super::super::{
    CharacteristicError, CharacteristicQuery, CurrentCharacteristics, MatchingStaticContribution,
    effect_application::CharacteristicEffectApplication, layer_order::ApplicableEffectPart,
    matching_static_contributions_for_scope,
};
use super::{Phase, apply_one};
use crate::state::{ContinuousLayer, StaticContributionSourceScope};
use vizier_content_magic::StaticOperation;
use vizier_core::ObjectId;

#[derive(Default)]
pub(super) struct Continuations<'a> {
    pub(super) land_colors: Vec<MatchingStaticContribution<'a>>,
    pub(super) artifact_bases: Vec<MatchingStaticContribution<'a>>,
    ability_removals: Vec<MatchingStaticContribution<'a>>,
}

impl<'a> Continuations<'a> {
    pub(super) fn bind_ability_removals(
        &mut self,
        contributions: &mut Vec<MatchingStaticContribution<'a>>,
    ) {
        contributions.retain(|contribution| !lingering_removal(contribution));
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

pub(in crate::state::characteristics) fn is_type_operation(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::ChangeSelectedCardTypes { .. }
            | StaticOperation::SetBasicLandType(_)
            | StaticOperation::SetNonbasicLandType(_)
            | StaticOperation::GrantSelectedSupertype(_)
            | StaticOperation::RemoveSelectedSupertype(_)
            | StaticOperation::SetAttachedChosenBasicLandType
            | StaticOperation::AnimateBasicLand { .. }
            | StaticOperation::AnimateNoncreatureArtifactManaValue { .. }
    )
}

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
    if !resolved.is_empty() {
        effect_application(query, object).apply(resolved, current, None)?;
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

#[derive(Clone, Copy)]
pub(super) struct MatchingScope {
    pub(super) sources: StaticContributionSourceScope,
    pub(super) include_retained: bool,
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
    // Preserve the resolved parts' existing dependency order as we insert
    // matching static effects at their timestamps.
    let application = effect_application(query, object);
    let mut resolved = resolved_types(effects);
    loop {
        let next = contributions.iter().position(|contribution| {
            is_type_operation(&contribution.operation) && !applied.contains(contribution)
        });
        if let Some((effect, rest)) = resolved.split_first()
            && next.is_none_or(|index| effect.timestamp < contributions[index].timestamp)
        {
            application.apply_one(effect, current, None)?;
            resolved = rest;
        } else if let Some(index) = next {
            let contribution = contributions.remove(index);
            apply_static(
                query,
                object,
                current,
                &contribution,
                &contributions,
                continuations,
            )?;
            applied.push(contribution);
        } else {
            super::super::land_types::grant_basic_land_mana(query.catalog, query.rules, current);
            return Ok(contributions);
        }
        // Either kind of type change can make another selector eligible.
        contributions = matching_static_contributions_for_scope(
            query.state,
            query.catalog,
            query.rules,
            object,
            current,
            scope.sources,
            scope.include_retained,
        )?;
    }
}

fn apply_static<'a>(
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
                continuations.artifact_bases.push(contribution.clone());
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
    Ok(())
}
