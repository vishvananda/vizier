//! Rules 116.2j and 702.106c: the owner of a face-down conspiracy may turn it
//! face up whenever they have priority. It is a special action without a
//! cost. Rule 315.7: only that player may look at the card while it is face
//! down. All work is linear in the command zone.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::command::{BoundaryPlan, rejected};
use super::{AbilityActivation, CommandRejection, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::agenda::is_hidden;
use crate::state::{MagicEventKind, ObjectReference, RulesSource, ZoneKind};
use vizier_core::{ObjectId, PlayerId};

/// Whether `object` is a face-down conspiracy of `player` in the command zone.
pub(super) fn owns_hidden(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    engine.state.objects().get(object).is_some_and(|row| {
        is_hidden(row)
            && row.location == engine.location(ZoneKind::Command, None)
            && engine.owner(object) == Some(player)
    })
}

/// The action takes the place of the first printed ability, the keyword.
pub(super) fn is_action(engine: &MagicEngine, activation: AbilityActivation) -> bool {
    activation.ability_ordinal == 0
        && engine
            .state
            .objects()
            .get(activation.source)
            .is_some_and(|row| {
                is_hidden(row) && row.location == engine.location(ZoneKind::Command, None)
            })
}

pub(super) fn turn_face_up(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    if engine.priority_holder() != Some(meta.player) {
        return rejected(CommandRejection::NoPriority);
    }
    if !owns_hidden(engine, meta.player, object) {
        return rejected(CommandRejection::UnknownAbility);
    }
    let Some(card) = engine
        .state
        .objects()
        .get(object)
        .and_then(|row| row.representation.card_like())
    else {
        return rejected(CommandRejection::NotCard);
    };
    let before = card.face.clone();
    let mut after = before.clone();
    after.face_down = None;
    let plan = BoundaryPlan {
        before: vec![MagicEventKind::FaceStateChanged {
            object,
            before,
            after,
        }],
        ..Default::default()
    };
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(object)),
        plan,
        meta.player,
    )
}
