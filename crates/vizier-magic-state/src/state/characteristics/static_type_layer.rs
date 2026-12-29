//! Apply static and resolved effects together in layer four.
use super::super::{
    CharacteristicError, CharacteristicQuery, CurrentCharacteristics, MatchingStaticContribution,
    effect_application::CharacteristicEffectApplication, layer_order::ApplicableEffectPart,
    matching_static_contributions_for_scope, static_matching::MatchingScope,
};
use super::{Phase, apply_one};
use crate::state::ContinuousLayer;
use vizier_content_magic::{CardTypeChangeMode, DefinitionCatalog, StaticOperation};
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
    // A two-part type/base program chooses its objects when its layer-four
    // part starts, even if the selector stops matching in a later layer.
    if is_clear_creature_subtypes(&contribution.operation)
        && paired_constant_base_program(query.catalog, contribution)?
    {
        lock_paired_base(contribution, contributions, &mut continuations.locked_bases);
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

fn lock_paired_base<'a>(
    change: &MatchingStaticContribution<'a>,
    contributions: &[MatchingStaticContribution<'a>],
    locked: &mut Vec<MatchingStaticContribution<'a>>,
) {
    for base in contributions {
        if matches!(
            base.operation,
            StaticOperation::SetConstantBasePowerToughness { .. }
        ) && same_program(change, base)
            && !locked.contains(base)
        {
            locked.push(base.clone());
        }
    }
}

/// Match only the currently supported two-operation program; a base-only or
/// different multi-operation contribution keeps its existing lifecycle.
fn paired_operations(operations: &[StaticOperation]) -> bool {
    match operations {
        [first, second] => {
            (is_clear_creature_subtypes(first)
                && matches!(
                    second,
                    StaticOperation::SetConstantBasePowerToughness { .. }
                ))
                || (is_clear_creature_subtypes(second)
                    && matches!(first, StaticOperation::SetConstantBasePowerToughness { .. }))
        }
        _ => false,
    }
}

fn is_clear_creature_subtypes(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::ChangeSelectedCardTypes {
            card_types,
            subtype: None,
            type_change: CardTypeChangeMode::ClearCreatureSubtypes,
        } if *card_types == [None; 4]
    )
}

pub(in crate::state::characteristics) fn paired_constant_base_program(
    catalog: &DefinitionCatalog,
    contribution: &MatchingStaticContribution<'_>,
) -> Result<bool, CharacteristicError> {
    if contribution.condition.is_some() {
        return Ok(false);
    }
    let ability = catalog
        .ability(contribution.source_ability)
        .ok_or(CharacteristicError::UnknownAbility)?;
    let program = ability
        .static_contributions
        .get(contribution.source_position.1)
        .ok_or(CharacteristicError::UnknownEffectOperation)?
        .program;
    let operations = catalog
        .static_operations(program)
        .map_err(|_| CharacteristicError::UnknownEffectOperation)?;
    Ok(paired_operations(operations))
}

fn same_program(a: &MatchingStaticContribution<'_>, b: &MatchingStaticContribution<'_>) -> bool {
    a.source == b.source
        && a.source_ability == b.source_ability
        && a.timestamp == b.timestamp
        && a.source_position.0 == b.source_position.0
        && a.source_position.1 == b.source_position.1
}

#[cfg(test)]
mod tests {
    use super::{is_clear_creature_subtypes, lock_paired_base, paired_operations, same_program};
    use crate::state::{Timestamp, characteristics::MatchingStaticContribution};
    use vizier_content_magic::{AbilityDefId, CardTypeChangeMode, StaticOperation};
    use vizier_core::{ObjectId, PlayerId};

    fn change() -> StaticOperation {
        StaticOperation::ChangeSelectedCardTypes {
            card_types: [None; 4],
            subtype: None,
            type_change: CardTypeChangeMode::ClearCreatureSubtypes,
        }
    }

    fn base() -> StaticOperation {
        StaticOperation::SetConstantBasePowerToughness {
            power: 3,
            toughness: 3,
        }
    }

    fn contribution(
        position: (u32, usize, usize),
        operation: StaticOperation,
    ) -> MatchingStaticContribution<'static> {
        MatchingStaticContribution {
            bound: None,
            started_before_power_toughness: true,
            excludes_creatures: false,
            source: ObjectId::from_parts(0, 1),
            source_controller: PlayerId(0),
            source_ability: AbilityDefId::from_index(0),
            source_position: position,
            timestamp: Timestamp(1),
            operation,
            selected_keyword: None,
            condition: None,
            value: None,
            required_keyword: None,
        }
    }

    #[test]
    fn paired_program_is_limited_to_the_two_supported_operations() {
        assert!(is_clear_creature_subtypes(&change()));
        assert!(paired_operations(&[change(), base()]));
        assert!(paired_operations(&[base(), change()]));
        assert!(!paired_operations(&[base()]));
        assert!(!paired_operations(&[change(), base(), base()]));
        assert!(!paired_operations(&[change(), change()]));
    }

    #[test]
    fn program_identity_includes_source_ability_and_grant_timestamp() {
        let kind = contribution((0, 2, 0), change());
        let base = contribution((0, 2, 1), base());
        assert!(same_program(&kind, &base));
        let mut different = base.clone();
        different.source = ObjectId::from_parts(1, 1);
        assert!(!same_program(&kind, &different));
        different = base.clone();
        different.source_ability = AbilityDefId::from_index(1);
        assert!(!same_program(&kind, &different));
        different = base.clone();
        different.timestamp = Timestamp(2);
        assert!(!same_program(&kind, &different));
        different = base.clone();
        different.source_position.0 += 1;
        assert!(!same_program(&kind, &different));
        different = base;
        different.source_position.1 += 1;
        assert!(!same_program(&kind, &different));
    }

    #[test]
    fn type_selection_locks_only_its_own_base_once() {
        let change = contribution((0, 2, 0), change());
        let base = contribution((0, 2, 1), base());
        let mut unrelated = base.clone();
        unrelated.source_ability = AbilityDefId::from_index(1);
        let mut other_program = base.clone();
        other_program.source_position.1 = 3;
        let candidates = [change.clone(), base.clone(), unrelated, other_program];
        let mut locked = Vec::new();
        lock_paired_base(&change, &candidates, &mut locked);
        lock_paired_base(&change, &candidates, &mut locked);
        assert_eq!(locked, [base]);
    }
}
