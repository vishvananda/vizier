//! The alternate spell face of adventurer and omen cards, and the exile
//! permission that only an Adventure gives.

use vizier_content_magic::{CardDefId, FaceDefId, Layout};
use vizier_core::{ObjectId, PlayerId};

use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::query::RulesQuery;
use super::{
    CardPack, CommandOrigin, CommandRejection, EngineFault, MagicCommandMeta, MagicEngine,
};
use crate::state::{
    ModeId, ObjectRole, RegionPlacement, Representation, RuleTag, StackChoices, ZoneChangeRequest,
    ZoneDestination, ZoneKind,
};

/// Marks only the exile successor of an Adventure spell that resolved, where
/// its owner cast it.
const RESOLVED_ADVENTURE: RuleTag = RuleTag(715_001);
/// The same mark of a spell that another player cast: the player is added to
/// this base, because only they may cast the card (rule 715.3d).
const RESOLVED_ADVENTURE_OF: u32 = 715_100;

fn resolved_mark(caster: PlayerId, owner: PlayerId) -> RuleTag {
    if caster == owner {
        RESOLVED_ADVENTURE
    } else {
        RuleTag(RESOLVED_ADVENTURE_OF + caster.0)
    }
}

pub(super) fn spell_face(pack: &CardPack, card: CardDefId) -> Option<FaceDefId> {
    let definition = pack.catalog().card(card)?;
    (definition.layout == Layout::Adventure)
        .then(|| definition.faces.get(1).copied())
        .flatten()
}

/// Whether the alternate face is an Omen. The source data gives an omen card
/// the layout of an adventurer card (rule 720.2).
pub(super) fn is_omen(pack: &CardPack, card: CardDefId) -> bool {
    let omen = pack.catalog().registries.subtypes.id_for("Omen");
    spell_face(pack, card)
        .and_then(|face| pack.catalog().face(face))
        .zip(omen)
        .is_some_and(|(face, omen)| face.type_line.subtypes.contains(&omen))
}

/// Whether the card shows an Adventure, which an omen card does not.
pub(super) fn shows_adventure(pack: &CardPack, card: CardDefId) -> bool {
    spell_face(pack, card).is_some() && !is_omen(pack, card)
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

/// The faces that a cast from the hand chooses between. A land main face is
/// played as a land and is never cast (rule 305.9), so only the spell face
/// remains.
pub(super) fn hand_cast_modes(pack: &CardPack, card: Option<CardDefId>) -> Vec<ModeId> {
    if card.is_some_and(|card| pack.is_land(card)) {
        vec![ModeId(2)]
    } else {
        vec![ModeId(1), ModeId(2)]
    }
}

/// The faces of `hand_cast_modes` that the cast can be. A spell has only the
/// characteristics of the chosen face (rules 601.3e and 715.3b), so a
/// prohibition and an offered cost judge each face. Where neither admits one,
/// the list stays and the cast is refused at its payment.
pub(super) fn face_modes(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    choices: &StackChoices,
) -> Vec<ModeId> {
    let definition = engine.card_definition(object);
    let all = hand_cast_modes(&engine.pack, definition);
    let Some(definition) = definition else {
        return all;
    };
    let main = engine
        .pack
        .catalog()
        .card(definition)
        .map(|card| card.default_face);
    let spell = spell_face(&engine.pack, definition);
    let allowed = all
        .iter()
        .copied()
        .filter(|mode| {
            let face = if *mode == ModeId(1) { main } else { spell };
            face.is_none_or(|face| {
                // A prohibition of a face with X reads the chosen X.
                (engine.pack.face_has_variable_mana_cost(face)
                    || engine
                        .described_face_allowed(player, face, 0, object)
                        .unwrap_or(true))
                    && super::offered_cost::takes_face(engine, player, object, choices, face)
            })
        })
        .collect::<Vec<_>>();
    if allowed.is_empty() { all } else { allowed }
}

/// Whether the card has a spell face that its land main face leaves as the
/// only spell (rule 715.3).
pub(super) fn is_land_with_spell_face(pack: &CardPack, card: CardDefId) -> bool {
    pack.is_land(card) && spell_face(pack, card).is_some()
}

/// Whether a permission lets `player` cast the Adventure face of a card in a
/// graveyard, in exile or on top of their library. The cast then asks which
/// face it is for (rules 715.3 and 715.3a).
pub(super) fn is_granted_adventure(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> bool {
    let query = engine.rules_query();
    let Some(card) = query.object(object) else {
        return false;
    };
    // Only a card with a spell face has something to ask.
    let Some(adventure) = engine
        .card_definition(object)
        .and_then(|definition| spell_face(&engine.pack, definition))
    else {
        return false;
    };
    let exiled = card.location == query.location(ZoneKind::Exile, None);
    let in_zone = matches!(card.role, ObjectRole::ZoneCard)
        && (exiled || engine.object_in_player_region(object, ZoneKind::Graveyard, player));
    if !in_zone && !super::library_top_permission::is_top(engine, player, object) {
        return false;
    }
    super::play_grant::permits_face(engine, player, object, adventure)
        || super::mayhem::can_play(engine, object, player)
        || super::graveyard_spell_permission::grants(
            engine,
            player,
            object,
            adventure,
            &StackChoices::default(),
        )
        // The choice of a face does not go on to the choice between two
        // permissions.
        .allows_one()
}

/// A static rule can give flash to one face of the card only. The player
/// cannot then choose the other face at a time that this rule alone allows
/// (rule 601.3e).
pub(super) fn timing_allows(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    selections: &[ModeId],
) -> Result<(), CommandRejection> {
    if !is_hand_cast_choice(engine, object, player) || engine.sorcery_timing(player) {
        return Ok(());
    }
    let Some(definition) = engine.card_definition(object) else {
        return Ok(());
    };
    let creature = engine
        .pack
        .catalog()
        .card(definition)
        .map(|card| card.default_face);
    let adventure = spell_face(&engine.pack, definition);
    let (chosen, other) = match selections {
        [ModeId(1)] => (creature, adventure),
        [ModeId(2)] => (adventure, creature),
        [..] => return Ok(()),
    };
    let allowed = chosen.is_some_and(|face| {
        engine.pack.can_cast_face_at_instant_speed(face)
            || engine.flash_permitted(player, object, Some(face))
    }) || !other.is_some_and(|face| engine.face_has_standing_flash(player, face));
    if allowed {
        Ok(())
    } else {
        Err(CommandRejection::SorceryTiming)
    }
}

pub(super) fn mode_contract(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<(u32, u32, Vec<ModeId>)> {
    let InFlightSubject::Cast(object) = cursor.subject else {
        return None;
    };
    (is_hand_cast_choice(engine, object, cursor.decision_player)
        || is_granted_adventure(engine, object, cursor.decision_player))
    .then(|| {
        (
            1,
            1,
            face_modes(engine, cursor.decision_player, object, &cursor.cast_choices),
        )
    })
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
    if !is_hand_cast_choice(engine, object, viewer) && !is_granted_adventure(engine, object, viewer)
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
        hand_cast_modes(&engine.pack, engine.card_definition(object)),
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

    /// Whether the cast of `object` now asks which of its faces it is for.
    pub(super) fn asks_adventure_face(&self, object: ObjectId) -> bool {
        self.in_flight.as_ref().is_some_and(|cursor| {
            cursor.subject == InFlightSubject::Cast(object)
                && matches!(cursor.stage, InFlightStage::Modes { .. })
        })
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

/// Whether the object is a spell that was cast as an Omen, or a copy of one
/// (rule 720.3c).
pub(super) fn is_omen_spell(query: RulesQuery<'_>, object: ObjectId) -> bool {
    is_adventure_spell(query, object)
        && query
            .card_definition(object)
            .is_some_and(|card| is_omen(query.pack, card))
}

/// Whether `player` cast the Adventure that left this card in exile, so they
/// may cast the card (rule 715.3d).
pub(super) fn exiled_main_face_is_castable(
    query: RulesQuery<'_>,
    object: ObjectId,
    player: PlayerId,
) -> bool {
    let Some(owner) = query.owner(object) else {
        return false;
    };
    query.object(object).is_some_and(|value| {
        let Representation::CardLike(card) = &value.representation else {
            return false;
        };
        card.face.cast_method == Some(resolved_mark(player, owner))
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
    let request = destination(query, object, owner)?;
    if query.pack.has_epic() {
        Ok(super::epic::resolved_move(query, object, request))
    } else {
        Ok(request)
    }
}

fn destination(
    query: RulesQuery<'_>,
    object: ObjectId,
    owner: PlayerId,
) -> Result<ZoneChangeRequest, EngineFault> {
    // An instruction that moved the spell leaves no graveyard move for rebound,
    // buyback or Adventure to replace.
    if let Some(request) = super::spell_exit::resolved_move(query, object, owner)? {
        return Ok(request);
    }
    if let Some(request) = super::rebound::replacement_move(query, object) {
        return Ok(request);
    }
    if let Some(request) = super::paradigm::replacement_move(query, object) {
        return Ok(request);
    }
    let ordinary = super::zone_move::spell_after_stack(query, object, owner)?;
    let ordinary = if query
        .stack_spell(object)
        .is_some_and(|spell| spell.choices.buyback_paid)
    {
        super::buyback::resolved_move(query, object, owner, ordinary)
    } else {
        ordinary
    };
    if let Some(request) = super::resolves_instead::replacement_move(query, object, &ordinary)? {
        return Ok(request);
    }
    if !is_adventure_spell(query, object) || matches!(ordinary.destination, ZoneDestination::Retire)
    {
        return Ok(ordinary);
    }
    let caster = query
        .stack_spell(object)
        .map_or(owner, |spell| spell.controller);
    Ok(ZoneChangeRequest::move_to(
        object,
        query.address().game,
        query.location(ZoneKind::Exile, None),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    )
    .with_cast_method(Some(resolved_mark(caster, owner))))
}
