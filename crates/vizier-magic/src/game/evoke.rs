//! Evoke alternative-cost announcement. The normal casting path owns payment and timing.
use super::{
    CommandRejection, MagicCommandMeta, MagicEngine, MagicOutcome,
    command::{faulted, rejected},
    in_flight::{InFlightAction, InFlightSubject},
};
use crate::state::{ModeId, RuleTag, StackChoices};
use vizier_content_magic::CostExprId;
use vizier_core::ObjectId;

pub(super) const EVOKE_CAST: RuleTag = RuleTag(70_274);
pub(super) const CAST_OPTIONS: [ModeId; 2] = [ModeId(1), ModeId(2)];

pub(super) fn cost_id(engine: &MagicEngine, object: ObjectId) -> Option<CostExprId> {
    engine
        .pack
        .default_face(engine.card_definition(object)?)?
        .evoke_cost
}

pub(super) fn can_elect(
    engine: &MagicEngine,
    object: ObjectId,
    player: vizier_core::PlayerId,
) -> bool {
    cost_id(engine, object).is_some()
        && !engine.cost_is_set_by_the_permission(player, object)
        && super::delayed_free_cast::cast_context(engine, object, player).is_none()
        && super::cascade::cast_context(engine, object, player).is_none()
        && !super::plot::can_cast(engine, player, object)
        && super::madness::cast_source(engine, object, player).is_none()
        && !super::escape::can_cast(engine, object, player)
        && !super::flashback::can_cast(engine, object, player)
        && !super::graveyard_power_cast::can_cast(engine, object, player)
        && !super::mayhem::can_play(engine, object, player)
        && !super::foretell::can_cast(engine, object, player)
        && !super::airbend::can_cast(engine, object, player)
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    if engine.priority_holder() != Some(meta.player) {
        return rejected(CommandRejection::NoPriority);
    }
    if !engine.can_announce_cast(meta.player, object) {
        return rejected(CommandRejection::NotInHand);
    }
    let cursor = match InFlightAction::for_subject_modes(
        &engine.state,
        meta,
        InFlightSubject::Cast(object),
        1,
        1,
        CAST_OPTIONS.to_vec(),
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(cursor);
    engine.pending_mode_decision().map_or_else(
        || faulted(super::EngineFault::DecisionRouting),
        MagicOutcome::SuspendedModes,
    )
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    selected: &[ModeId],
) -> MagicOutcome {
    let choices = StackChoices {
        evoked: selected == [ModeId(2)],
        ..Default::default()
    };
    engine.resume_cast_choices(meta, object, choices)
}

pub(super) fn has_nonmana_cost(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    matches!(subject, InFlightSubject::Cast(_))
        && engine
            .card_definition(subject.object())
            .and_then(|card| engine.pack.default_face(card))
            .is_some_and(|face| !face.evoke_additional_costs.is_empty())
}

pub(super) fn observed_cast_method(
    role: &crate::state::ObjectRole,
) -> Option<crate::state::CastMethod> {
    match role {
        crate::state::ObjectRole::Spell(spell) => Some(spell.cast_via),
        _ => None,
    }
}
