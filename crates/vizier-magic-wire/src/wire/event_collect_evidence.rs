//! Additive collection-event payload, separate from ordinary exile events.
use super::{
    MagicEventKind, WireError, decode_game_id, decode_player, encode_game_id, encode_player,
    required, wire,
};

pub(super) fn encode(value: &MagicEventKind) -> wire::magic_event_kind::Kind {
    let MagicEventKind::EvidenceCollected {
        game,
        player,
        reflexive,
    } = value
    else {
        unreachable!("collection payload encoder owns this named event arm");
    };
    wire::magic_event_kind::Kind::EvidenceCollected(wire::EvidenceCollected {
        game: Some(encode_game_id(*game)),
        player: Some(encode_player(*player)),
        reflexive: reflexive
            .as_ref()
            .map(|(source, ability)| wire::ReflexiveCollection {
                source: Some(super::encode_reference(source)),
                ability: Some(super::super::encode_ability_definition_id(*ability)),
            }),
    })
}

pub(super) fn decode(value: wire::EvidenceCollected) -> Result<MagicEventKind, WireError> {
    Ok(MagicEventKind::EvidenceCollected {
        game: decode_game_id(value.game, "evidence_collected.game")?,
        player: decode_player(required(value.player, "evidence_collected.player")?),
        reflexive: value
            .reflexive
            .map(|value| {
                Ok((
                    super::decode_reference(required(value.source, "reflexive.source")?)?,
                    super::super::decode_ability_definition_id(value.ability, "reflexive.ability")?,
                ))
            })
            .transpose()?,
    })
}
