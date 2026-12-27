//! Control of a player in the turn schedule (CR 723).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_magic::state::{ControlSpan, PlayerControl};

use super::{
    WireError, decode_player, decode_reference, encode_player, encode_reference, required, wire,
};

pub(super) fn encode(controls: &[PlayerControl]) -> Vec<wire::PlayerControl> {
    controls
        .iter()
        .map(|control| wire::PlayerControl {
            controller: Some(encode_player(control.controller)),
            controlled: Some(encode_player(control.controlled)),
            span: match control.span {
                ControlSpan::NextTurn => wire::PlayerControlSpan::NextTurn as i32,
                ControlSpan::NextCombat => wire::PlayerControlSpan::NextCombat as i32,
            },
            active: control.active,
            source: Some(encode_reference(&control.source)),
        })
        .collect()
}

pub(super) fn decode(values: Vec<wire::PlayerControl>) -> Result<Vec<PlayerControl>, WireError> {
    values
        .into_iter()
        .map(|value| {
            let span = match wire::PlayerControlSpan::try_from(value.span) {
                Ok(wire::PlayerControlSpan::NextTurn) => ControlSpan::NextTurn,
                Ok(wire::PlayerControlSpan::NextCombat) => ControlSpan::NextCombat,
                Ok(wire::PlayerControlSpan::Unspecified) | Err(_) => {
                    return Err(WireError::new(
                        super::super::super::WireErrorKind::InvalidDomain,
                        "turn.player_controls.span",
                    ));
                }
            };
            Ok(PlayerControl {
                controller: decode_player(required(
                    value.controller,
                    "turn.player_controls.controller",
                )?),
                controlled: decode_player(required(
                    value.controlled,
                    "turn.player_controls.controlled",
                )?),
                span,
                source: decode_reference(required(value.source, "turn.player_controls.source")?)?,
                active: value.active,
            })
        })
        .collect()
}
