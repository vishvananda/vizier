use vizier_core::ObjectId;

use super::super::{
    ContinuousLayer, Duration, EffectDependencyId, EffectId, EffectKind, EffectKindId, MagicState,
    Timestamp, TypedValue,
};
use super::{CharacteristicError, duration_active};

#[derive(Debug, Clone, Copy)]
pub(super) struct ApplicableEffectPart<'a> {
    pub(super) operation: EffectKindId,
    pub(super) captures: &'a [TypedValue],
    pub(super) layer: ContinuousLayer,
    pub(super) timestamp: Timestamp,
    pub(super) effect: EffectId,
    pub(super) part: usize,
    depends_on: &'a [EffectId],
    reads: &'a [EffectDependencyId],
    writes: &'a [EffectDependencyId],
}

pub(super) fn ordered_applicable_effects(
    state: &MagicState,
    object: ObjectId,
) -> Result<Vec<ApplicableEffectPart<'_>>, CharacteristicError> {
    ordered_applicable_effects_kept(state, object, |_| true)
}

/// The applicable effects `keep` admits by their duration, in layer order.
pub(super) fn ordered_applicable_effects_kept(
    state: &MagicState,
    object: ObjectId,
    keep: impl Fn(&Duration) -> bool,
) -> Result<Vec<ApplicableEffectPart<'_>>, CharacteristicError> {
    let mut effects = Vec::new();
    let game = state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    for (id, part_index) in state.characteristic_effect_candidates(game, object)? {
        let Some(effect) = state.effects().get(id) else {
            continue;
        };
        let EffectKind::Continuous(continuous) = &effect.kind else {
            continue;
        };
        if effect.game != game
            || !duration_active(state, &effect.duration)
            || !keep(&effect.duration)
        {
            continue;
        }
        let Some(part) = continuous.parts.get(part_index) else {
            continue;
        };
        effects.push(ApplicableEffectPart {
            operation: part.operation,
            captures: part
                .captures(&effect.captured)
                .ok_or(CharacteristicError::InvalidEffectCaptureRange)?,
            layer: part.layer,
            timestamp: part.timestamp,
            effect: id,
            part: part_index,
            depends_on: &part.depends_on,
            reads: &part.reads,
            writes: &part.writes,
        });
    }
    Ok(order_effects(effects))
}

fn order_effects(effects: Vec<ApplicableEffectPart<'_>>) -> Vec<ApplicableEffectPart<'_>> {
    #[cfg(any(test, feature = "runtime-profiling"))]
    super::super::profile::record_characteristic_effect_ordering(effects.len());
    // Magic chooses the CR 613.8 timestamp fallback for circular dependencies.
    vizier_engine::effect_order::order_with_cycle_fallback(
        effects,
        |effect| effect.layer,
        |effect| (effect.timestamp, effect.effect, effect.part),
        depends_on,
    )
}

pub(super) fn depends_on(
    effect: &ApplicableEffectPart<'_>,
    other: &ApplicableEffectPart<'_>,
) -> bool {
    effect.depends_on.contains(&other.effect) || intersects(effect.reads, other.writes)
}

use vizier_engine::effect_order::sorted_intersects as intersects;

#[cfg(test)]
mod tests {
    use super::*;

    const CAPTURES: &[TypedValue] = &[];

    fn part(effect: EffectId, timestamp: u64, depends_on: &[EffectId]) -> ApplicableEffectPart<'_> {
        ApplicableEffectPart {
            operation: EffectKindId(effect.slot),
            captures: CAPTURES,
            layer: ContinuousLayer::Color,
            timestamp: Timestamp(timestamp),
            effect,
            part: 0,
            depends_on,
            reads: &[],
            writes: &[],
        }
    }

    #[test]
    fn dependency_wins_when_dependent_has_earlier_timestamp() {
        let prerequisite = EffectId::from_parts(1, 1);
        let dependent = EffectId::from_parts(2, 1);
        let dependencies = [prerequisite];

        let ordered = order_effects(vec![
            part(prerequisite, 20, &[]),
            part(dependent, 10, &dependencies),
        ]);

        assert_eq!(
            ordered.iter().map(|part| part.effect).collect::<Vec<_>>(),
            vec![prerequisite, dependent]
        );
    }

    #[test]
    fn dependency_keeps_prerequisite_with_earlier_timestamp_first() {
        let prerequisite = EffectId::from_parts(1, 1);
        let dependent = EffectId::from_parts(2, 1);
        let dependencies = [prerequisite];

        let ordered = order_effects(vec![
            part(prerequisite, 10, &[]),
            part(dependent, 20, &dependencies),
        ]);

        assert_eq!(
            ordered.iter().map(|part| part.effect).collect::<Vec<_>>(),
            vec![prerequisite, dependent]
        );
    }
}
