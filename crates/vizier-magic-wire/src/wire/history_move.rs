//! One recorded move of the rules history, shared by the state, client and
//! recipient encodings.

#![forbid(clippy::wildcard_enum_match_arm)]
use std::sync::Arc;
use vizier_content_magic::{CardNameId, KeywordAbilityId, SubtypeId};
use vizier_core::PlayerId;
use vizier_magic::state::{HistoryDamage, HistoryMove};
use vizier_protocol::vizier::mtg::v2 as wire;
use vizier_rules::HistoryZone;

pub(super) fn encode_history_move(value: &HistoryMove) -> wire::HistoryMove {
    wire::HistoryMove {
        from: value.from.map_or(0, |zone| u32::from(zone.tag())),
        to: value.to.map_or(0, |zone| u32::from(zone.tag())),
        departed: value.departed,
        card_types: u32::from(value.card_types),
        supertypes: u32::from(value.supertypes),
        subtypes: value.subtypes.iter().map(|id| id.index()).collect(),
        colors: u32::from(value.colors),
        mana_value: value.mana_value,
        power: value.power,
        toughness: value.toughness,
        token: value.token,
        attacked: value.attacked,
        kindred: value.kindred,
        sacrificed: value.sacrificed,
        kicked: value.kicked,
        treasure_mana: value.treasure_mana,
        face_down: value.face_down,
        modified: value.modified,
        keywords: value.keywords.iter().map(|id| id.index()).collect(),
        cast_names: value
            .cast_names
            .iter()
            .flatten()
            .map(|id| id.index())
            .collect(),
        controller: value.controller.map(|player| player.0),
        owner: value.owner.0,
        damage: value.damage.map(|damage| wire::RecordedDamage {
            combat: damage.combat,
            amount: damage.amount,
            player: damage.player.map(|player| player.0),
            permanent: damage.permanent,
            spell: damage.spell,
            source: damage.source,
        }),
    }
}

/// A paired interaction uses the same wire characteristics as a move.
pub(super) fn decode_pair_face(value: wire::HistoryMove) -> Result<Arc<HistoryMove>, &'static str> {
    let face = decode_history_move(value)?;
    if !face.valid_pair_face() {
        return Err("history_move.cast_names");
    }
    Ok(face)
}

/// The move, or the name of the field that holds no admitted value.
pub(super) fn decode_history_move(
    value: wire::HistoryMove,
) -> Result<Arc<HistoryMove>, &'static str> {
    let zone = |tag: u32, field: &'static str| {
        if tag == 0 {
            return Ok(None);
        }
        u8::try_from(tag)
            .ok()
            .and_then(HistoryZone::from_tag)
            .map(Some)
            .ok_or(field)
    };
    let bits = |value: u32, field: &'static str| u8::try_from(value).map_err(|_| field);
    if !value.subtypes.windows(2).all(|pair| pair[0] < pair[1]) {
        return Err("history_move.subtypes");
    }
    if !value.keywords.windows(2).all(|pair| pair[0] < pair[1]) {
        return Err("history_move.keywords");
    }
    let mut cast_names = [None, None];
    if value.cast_names.len() > cast_names.len() {
        return Err("history_move.cast_names");
    }
    for (slot, name) in cast_names.iter_mut().zip(value.cast_names) {
        *slot = Some(CardNameId::from_index(name));
    }
    let change = HistoryMove {
        cast_names,
        from: zone(value.from, "history_move.from")?,
        to: zone(value.to, "history_move.to")?,
        departed: value.departed,
        card_types: bits(value.card_types, "history_move.card_types")?,
        supertypes: bits(value.supertypes, "history_move.supertypes")?,
        subtypes: value
            .subtypes
            .into_iter()
            .map(SubtypeId::from_index)
            .collect(),
        colors: bits(value.colors, "history_move.colors")?,
        mana_value: value.mana_value,
        power: value.power,
        toughness: value.toughness,
        token: value.token,
        attacked: value.attacked,
        kindred: value.kindred,
        sacrificed: value.sacrificed,
        kicked: value.kicked,
        treasure_mana: value.treasure_mana,
        face_down: value.face_down,
        modified: value.modified,
        keywords: value
            .keywords
            .into_iter()
            .map(KeywordAbilityId::from_index)
            .collect(),
        controller: value.controller.map(PlayerId),
        owner: PlayerId(value.owner),
        damage: value.damage.map(|damage| HistoryDamage {
            combat: damage.combat,
            amount: damage.amount,
            player: damage.player.map(PlayerId),
            permanent: damage.permanent,
            spell: damage.spell,
            source: damage.source,
        }),
    };
    if !change.consistent() {
        return Err("history_move");
    }
    Ok(Arc::new(change))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn treasure_mana_receipt_is_confined_to_cast_arrivals() {
        let mut cast = wire::HistoryMove {
            to: u32::from(HistoryZone::Stack.tag()),
            controller: Some(1),
            owner: 1,
            face_down: true,
            treasure_mana: true,
            ..Default::default()
        };
        let decoded = decode_history_move(cast.clone()).unwrap();
        assert_eq!(encode_history_move(&decoded), cast);
        assert!(decode_pair_face(cast.clone()).is_err());
        cast.controller = None;
        assert!(decode_history_move(cast.clone()).is_err());
        cast.controller = Some(1);
        cast.departed = true;
        assert!(decode_history_move(cast.clone()).is_err());
        cast.departed = false;
        cast.to = u32::from(HistoryZone::Battlefield.tag());
        assert!(decode_history_move(cast.clone()).is_err());
        cast.to = 255;
        assert!(decode_history_move(cast).is_err());
    }

    #[test]
    fn only_public_cast_arrivals_carry_names() {
        let mut cast = wire::HistoryMove {
            to: u32::from(HistoryZone::Stack.tag()),
            controller: Some(1),
            owner: 1,
            cast_names: vec![7, 3],
            ..Default::default()
        };
        let decoded = decode_history_move(cast.clone()).unwrap();
        assert_eq!(encode_history_move(&decoded), cast);
        assert_eq!(
            decode_pair_face(cast.clone()),
            Err("history_move.cast_names")
        );
        let mut missing = cast.clone();
        missing.controller = None;
        assert!(decode_history_move(missing).is_err());
        let mut unbound = (*decoded).clone();
        unbound.cast_names[0] = None;
        assert!(!unbound.consistent());
        cast.cast_names.push(4);
        assert!(decode_history_move(cast.clone()).is_err());
        cast.cast_names = vec![7, 7];
        assert!(decode_history_move(cast.clone()).is_err());
        cast.cast_names.pop();
        cast.face_down = true;
        assert!(decode_history_move(cast.clone()).is_err());
        cast.face_down = false;
        cast.departed = true;
        assert!(decode_history_move(cast.clone()).is_err());
        cast.departed = false;
        cast.to = u32::from(HistoryZone::Graveyard.tag());
        assert!(decode_history_move(cast.clone()).is_err());
        cast.cast_names.clear();
        assert!(decode_history_move(cast.clone()).is_ok());
        assert!(decode_pair_face(cast.clone()).is_ok());
        cast.to = 255;
        assert!(decode_history_move(cast).is_err());
    }
}
