//! Continuous static programs whose printed duration outlasts their source.
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityZone, DefinitionCatalog, ProgramId, StaticContribution,
    StaticOperation,
};

use super::{
    AffectedSetPolicy, Duration, EffectKind, EffectState, LastKnownState, MagicState,
    ObjectReference, ObjectRole, RulesSource, SelectorId,
};

pub(crate) const SELECTOR: SelectorId = SelectorId(2);

pub(crate) const fn continues_after_departure(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::AnimateNoncreatureArtifactManaValue {
            continues_until_end_of_turn_after_source_leaves: true,
        } | StaticOperation::RemoveAllAbilities {
            continues_until_end_of_turn_after_source_leaves: true,
        }
    )
}

pub(crate) fn functions_on_battlefield(ability: &AbilityDefinition) -> bool {
    ability.kind == AbilityKind::Static
        && ability
            .active_zones
            .zones
            .iter()
            .any(|zone| matches!(zone, AbilityZone::Battlefield | AbilityZone::Any))
}

pub(crate) fn is_retained(effect: &EffectState) -> bool {
    matches!(
        &effect.kind,
        EffectKind::Continuous(continuous) if continuous.affected == AffectedSetPolicy::Dynamic(SELECTOR)
    )
}

pub(crate) fn source<'a>(
    state: &'a MagicState,
    effect: &EffectState,
) -> Option<&'a LastKnownState> {
    let RulesSource::Object(ObjectReference::LastKnown(id)) = effect.source else {
        return None;
    };
    let source = state.last_known.get(id)?;
    matches!(&source.object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        .then_some(source)
        .filter(|source| {
            source.game == effect.game
                && effect.controller.is_some()
                && source.characteristics.controller == effect.controller
        })
}

pub(crate) fn definition<'a>(
    catalog: &'a DefinitionCatalog,
    source: &LastKnownState,
    program: ProgramId,
) -> Option<(
    &'a AbilityDefinition,
    usize,
    &'a StaticContribution,
    &'a [StaticOperation],
)> {
    let operations = catalog.static_operations(program).ok()?;
    if !operations.iter().any(continues_after_departure) {
        return None;
    }
    let mut definitions = source
        .characteristics
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .filter(|ability| functions_on_battlefield(ability))
        .flat_map(|ability| {
            ability
                .static_contributions
                .iter()
                .enumerate()
                .map(move |(ordinal, contribution)| (ability, ordinal, contribution))
        })
        .filter(|(_, _, contribution)| contribution.program == program);
    let (ability, ordinal, contribution) = definitions.next()?;
    definitions
        .next()
        .is_none()
        .then_some((ability, ordinal, contribution, operations))
}

pub(crate) fn valid_shape(state: &MagicState, effect: &EffectState) -> bool {
    let EffectKind::Continuous(continuous) = &effect.kind else {
        return false;
    };
    continuous.parts.is_empty()
        && continuous.duration_conditions.is_empty()
        && effect.captured.is_empty()
        && matches!(effect.duration, Duration::UntilEndOfTurn(turn)
            if turn.game == effect.game && effect.flow == Some(turn.flow))
        && source(state, effect).is_some()
}
