//! Announcement and expiration of bestow's alternative Aura form (CR 702.103).
use super::in_flight::{InFlightStage, InFlightSubject};
use super::query_environment::RulesEnvironment;
use super::{EngineFault, MagicEngine};
pub(super) use crate::state::BESTOW_CAST;
use crate::state::{MagicEventKind, MagicState, ObjectRole, RelationEndpoint, RelationKind};
use vizier_content_magic::CostExprId;
use vizier_core::ObjectId;

pub(super) fn cost_id(engine: &MagicEngine, object: ObjectId) -> Option<CostExprId> {
    let face = engine
        .state
        .objects()
        .get(object)?
        .representation
        .card_like()?
        .face
        .face;
    let cost = engine.pack.catalog().face(face)?.bestow_cost?;
    if engine
        .owner(object)
        .is_some_and(|player| super::airbend::can_cast(engine, object, player))
    {
        return None;
    }
    Some(cost)
}

pub(super) fn variable_cost(engine: &MagicEngine, object: ObjectId) -> bool {
    cost_id(engine, object)
        .and_then(|cost| engine.pack.catalog().cost(cost))
        .is_some_and(|cost| {
            cost.symbols
                .contains(&vizier_content_magic::ManaSymbol::Variable)
        })
}

pub(super) fn valid_variables(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &crate::state::StackChoices,
) -> bool {
    cost_id(engine, object)
        .is_some_and(|cost| super::alternative_cost_variables::valid(engine, cost, choices))
}

#[inline]
pub(super) fn selected(engine: &MagicEngine, object: ObjectId) -> bool {
    if engine.in_flight.is_none() {
        return false;
    }
    selected_slow(engine, object)
}

#[cold]
#[inline(never)]
fn selected_slow(engine: &MagicEngine, object: ObjectId) -> bool {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return false;
    };
    if cursor.subject != InFlightSubject::Cast(object) {
        return false;
    }
    let (InFlightStage::Payment(choices)
    | InFlightStage::Targets { choices, .. }
    | InFlightStage::Variables { choices, .. }) = &cursor.stage
    else {
        return false;
    };
    choices.modes.first() == Some(&crate::state::ModeId(2)) && cost_id(engine, object).is_some()
}

pub(super) fn strip_form_mode(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &mut crate::state::StackChoices,
) {
    if !choices.modes.is_empty() && cost_id(engine, object).is_some() {
        choices.modes.remove(0);
    }
}

pub(super) fn bestowed(state: &MagicState, object: ObjectId) -> bool {
    state
        .objects()
        .get(object)
        .and_then(|object| object.representation.card_like())
        .is_some_and(|card| card.face.cast_method == Some(BESTOW_CAST))
}

pub(super) fn end_mutations(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut mutations = Vec::new();
    for object in state.objects_cast_with(BESTOW_CAST) {
        let Some(value) = state.active_object(object) else {
            continue;
        };
        if !matches!(&value.role, ObjectRole::Permanent(permanent) if !permanent.phased_out) {
            continue;
        }
        let card = value
            .representation
            .card_like()
            .ok_or(EngineFault::SpellDefinition)?;
        if super::state_based::valid_aura_attachment(state, queries, object, card.face.face)? {
            continue;
        }
        for (id, relation) in state.relations().iter() {
            if relation.kind == RelationKind::Attachment
                && relation.from == RelationEndpoint::Object(object)
            {
                mutations.push(MagicEventKind::RelationRemoved {
                    relation: id,
                    before: relation.clone(),
                });
            }
        }
        let before = card.face.clone();
        let mut after = before.clone();
        after.cast_method = None;
        mutations.push(MagicEventKind::FaceStateChanged {
            object,
            before,
            after,
        });
    }
    Ok(mutations)
}

pub(super) fn can_offer(
    engine: &MagicEngine,
    player: vizier_core::PlayerId,
    object: ObjectId,
    prohibited: &[vizier_content_magic::ExpansionCode],
) -> bool {
    if cost_id(engine, object).is_none() || !engine.may_cast_bestowed(player, object) {
        return false;
    }
    let meta = super::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: vizier_core::ClientCommandId(0),
        actor: vizier_core::ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: super::CommandOrigin::Player,
    };
    let Ok(mut cursor) = super::in_flight::InFlightAction::for_subject_modes(
        &engine.state,
        meta,
        InFlightSubject::Cast(object),
        1,
        1,
        vec![crate::state::ModeId(1), crate::state::ModeId(2)],
    ) else {
        return false;
    };
    let mut choices = crate::state::StackChoices::default();
    choices.modes.push(crate::state::ModeId(2));
    if cursor.begin_payment(choices).is_err() {
        return false;
    }
    let mut preview = engine.clone();
    preview.in_flight = Some(cursor);
    preview.can_offer_cast_form_with(player, object, prohibited)
}

#[cfg(test)]
#[path = "bestow_attached_flying_tests.rs"]
mod attached_flying_tests;
#[cfg(test)]
#[path = "bestow_tests.rs"]
pub(crate) mod tests;
