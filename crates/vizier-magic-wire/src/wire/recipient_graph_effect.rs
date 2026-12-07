//! Effect identity and scope mapping for the recipient graph codec.

use vizier_magic::SemanticEffectState;
use vizier_protocol::vizier::mtg::v2 as mtg;

use super::{Wired, ids, invalid};
use crate::wire::effect::{decode_effect_with, encode_effect_with};
#[path = "recipient_graph_component_value.rs"]
mod component_value;

pub(super) fn effect(value: &SemanticEffectState) -> Wired<mtg::EffectState> {
    let local = value.try_map_parts(
        |id, (), flow| Ok((ids::effect(*id)?, ids::game(), flow.map(|()| ids::flow()))),
        ids::source,
        |time| Ok(ids::timestamp(*time)),
        ids::duration,
        |kind| {
            kind.try_map_references(
                ids::reference,
                |time| Ok(ids::timestamp(*time)),
                |effect| ids::effect(*effect),
                |event| Ok(ids::event(*event)),
            )
        },
        component_value::encode,
    )?;
    Ok(encode_effect_with(&local, Clone::clone))
}

pub(super) fn semantic_effect(value: mtg::EffectState) -> Wired<SemanticEffectState> {
    decode_effect_with(value, Ok)?.try_map_parts(
        |id, game, flow| {
            if *game != ids::game() || flow.is_some_and(|flow| flow != ids::flow()) {
                return Err(invalid("graph.effect.scope"));
            }
            Ok((ids::semantic_effect(*id)?, (), flow.map(|_| ())))
        },
        ids::semantic_source,
        |time| Ok(ids::semantic_timestamp(*time)),
        ids::semantic_duration,
        |kind| {
            kind.try_map_references(
                ids::semantic_reference,
                |time| Ok(ids::semantic_timestamp(*time)),
                |effect| ids::semantic_effect(*effect),
                |event| Ok(ids::semantic_event(*event)),
            )
        },
        component_value::decode,
    )
}
