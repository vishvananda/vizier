//! The alternate spell face and immediate exile permission of adventure cards.

use vizier_content_magic::{CardDefId, FaceDefId, Layout};
use vizier_core::{ObjectId, PlayerId};

use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::query::RulesQuery;
use super::{CardPack, CommandOrigin, EngineFault, MagicCommandMeta, MagicEngine};
use crate::state::{
    ModeId, ObjectRole, RegionPlacement, Representation, RuleTag, StackChoices, ZoneChangeRequest,
    ZoneDestination, ZoneKind,
};

/// Marks only the exile successor of an Adventure spell that resolved.
pub(super) const RESOLVED_ADVENTURE: RuleTag = RuleTag(715_001);

pub(super) fn spell_face(pack: &CardPack, card: CardDefId) -> Option<FaceDefId> {
    let definition = pack.catalog().card(card)?;
    (definition.layout == Layout::Adventure)
        .then(|| definition.faces.get(1).copied())
        .flatten()
}

pub(super) fn is_hand_cast_choice(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> bool {
    engine.object_in_player_region(object, ZoneKind::Hand, player)
        && engine
            .card_definition(object)
            .and_then(|definition| spell_face(&engine.pack, definition))
            .is_some()
}

pub(super) fn mode_contract(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<(u32, u32, Vec<ModeId>)> {
    let InFlightSubject::Cast(object) = cursor.subject else {
        return None;
    };
    is_hand_cast_choice(engine, object, cursor.decision_player)
        .then(|| (1, 1, vec![ModeId(1), ModeId(2)]))
}

pub(super) fn is_instant_face(pack: &CardPack, card: CardDefId) -> bool {
    spell_face(pack, card)
        .and_then(|face| pack.catalog().face(face))
        .zip(pack.instant_type())
        .is_some_and(|(face, instant)| face.type_line.card_types.contains(&instant))
}

/// Preview the other cast form without changing the real announcement cursor.
pub(super) fn can_offer_adventure_spell(
    engine: &MagicEngine,
    viewer: PlayerId,
    object: ObjectId,
    prohibited: &[vizier_content_magic::ExpansionCode],
) -> bool {
    if !engine.object_in_player_region(object, ZoneKind::Hand, viewer)
        || engine
            .card_definition(object)
            .and_then(|id| spell_face(&engine.pack, id))
            .is_none()
    {
        return false;
    }
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: vizier_core::ClientCommandId(0),
        actor: vizier_core::ActorId(u64::from(viewer.0)),
        player: viewer,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    let subject = InFlightSubject::Cast(object);
    let Ok(mut cursor) = super::in_flight::InFlightAction::for_subject_modes(
        &engine.state,
        meta,
        subject,
        1,
        1,
        vec![ModeId(1), ModeId(2)],
    ) else {
        return false;
    };
    let mut choices = StackChoices::default();
    choices.modes.push(ModeId(2));
    if cursor.begin_payment(choices).is_err() {
        return false;
    }
    let mut preview = engine.clone();
    preview.in_flight = Some(cursor);
    preview.can_offer_cast_form_with(viewer, object, prohibited)
}

impl MagicEngine {
    pub(super) fn strip_adventure_cast_face_mode(
        &self,
        object: ObjectId,
        choices: &mut crate::state::StackChoices,
    ) {
        if self
            .card_definition(object)
            .and_then(|id| spell_face(&self.pack, id))
            .is_some()
            && matches!(choices.modes.first(), Some(crate::state::ModeId(1 | 2)))
        {
            choices.modes.remove(0);
        }
    }

    pub(super) fn chose_adventure_face(&self, object: ObjectId) -> bool {
        let Some(cursor) = self.in_flight.as_ref() else {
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
        choices.modes.first() == Some(&crate::state::ModeId(2))
            && self
                .card_definition(object)
                .and_then(|id| spell_face(&self.pack, id))
                .is_some()
    }
}

pub(super) fn is_adventure_spell(query: RulesQuery<'_>, object: ObjectId) -> bool {
    let Some(definition) = query.card_definition(object) else {
        return false;
    };
    let Some(adventure) = spell_face(query.pack, definition) else {
        return false;
    };
    query.object(object).is_some_and(|object| {
        matches!(
            &object.representation,
            Representation::CardLike(card) if card.face.face == adventure
        )
    })
}

pub(super) fn exiled_main_face_is_castable(query: RulesQuery<'_>, object: ObjectId) -> bool {
    query.object(object).is_some_and(|value| {
        let Representation::CardLike(card) = &value.representation else {
            return false;
        };
        card.face.cast_method == Some(RESOLVED_ADVENTURE)
            && query
                .card_definition(object)
                .and_then(|definition| spell_face(query.pack, definition))
                .is_some()
    })
}

pub(super) fn resolved_spell_move<'a>(
    query: impl Into<RulesQuery<'a>>,
    object: ObjectId,
    owner: PlayerId,
) -> Result<ZoneChangeRequest, EngineFault> {
    let query = query.into();
    if let Some(request) = super::rebound::replacement_move(query, object) {
        return Ok(request);
    }
    let ordinary = super::zone_move::spell_after_stack(query, object, owner)?;
    let ordinary = super::buyback::resolved_move(query, object, owner, ordinary);
    if !is_adventure_spell(query, object) || matches!(ordinary.destination, ZoneDestination::Retire)
    {
        return Ok(ordinary);
    }
    Ok(ZoneChangeRequest::move_to(
        object,
        query.address().game,
        query.location(ZoneKind::Exile, None),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    )
    .with_cast_method(Some(RESOLVED_ADVENTURE)))
}
