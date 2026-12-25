//! "If a creature would enter and it wasn't cast, exile it instead" (rules
//! 614.1a and 614.12). A permanent spell that resolves was cast; every other
//! move to the battlefield is not a cast. One pass over the requests of a
//! move.
//!
//! A limit: a card that an effect puts onto the battlefield from the stack
//! counts as cast.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::borrow::Cow;

use super::EngineFault;
use super::entry_restriction::Entrant;
use super::query::RulesQuery;
use crate::cardpack::CardPack;
use crate::state::{
    CardSubstrate, CharacteristicRules, MagicState, ObjectRole, RegionPlacement, Representation,
    VirtualObjectKind, ZoneChangeRequest, ZoneDestination, ZoneKind,
};

pub(super) fn replace_requests<'a>(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    requests: &'a [ZoneChangeRequest],
) -> Result<Cow<'a, [ZoneChangeRequest]>, EngineFault> {
    let query = RulesQuery::new(state, pack, rules);
    let mut replaced = Cow::Borrowed(requests);
    for (index, request) in requests.iter().enumerate() {
        let ZoneDestination::Move {
            game,
            location,
            role,
            copy,
            face,
            ..
        } = &request.destination
        else {
            continue;
        };
        let ObjectRole::Permanent(entering) = role.as_ref() else {
            continue;
        };
        if *game != state.active_game_id()
            || *location != query.location(ZoneKind::Battlefield, None)
        {
            continue;
        }
        let Some(object) = query.object(request.object) else {
            continue;
        };
        let spell_copy = matches!(
            &object.representation,
            Representation::CardLike(card) if matches!(
                card.substrate,
                CardSubstrate::Virtual {
                    kind: VirtualObjectKind::SpellCopy,
                    ..
                }
            )
        );
        if !spell_copy && object.location == query.location(ZoneKind::Stack, None) {
            continue;
        }
        let entrant = Entrant::Move {
            object: request.object,
            copy: copy.as_deref(),
            face: *face,
        };
        if !query.uncast_entry_exiled(entering.base_controller, entrant)? {
            continue;
        }
        let mut next = ZoneChangeRequest::move_to(
            request.object,
            object.game,
            query.location(ZoneKind::Exile, None),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        );
        next.reason = request.reason;
        replaced.to_mut()[index] = next;
    }
    Ok(replaced)
}
