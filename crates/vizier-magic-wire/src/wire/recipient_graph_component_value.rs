//! Recipient effect operands have their own physical-card role encoding.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{Wired, ids, invalid};
use crate::wire::{
    decode_card_id, decode_player, decode_typed, encode_card_id, encode_player, encode_typed,
    required,
};
use vizier_magic::state::TypedValue;
use vizier_magic::{SemanticComponentReference, SemanticObjectReference};
use vizier_protocol::vizier::mtg::v2 as wire;

type Value = TypedValue<SemanticObjectReference, SemanticComponentReference>;

pub(super) fn encode(value: &Value) -> Wired<wire::TypedValue> {
    let TypedValue::Component(component) = value else {
        return value
            .try_map_references(ids::reference, |_| Err(invalid("graph.effect.component")))
            .map(|value| encode_typed(&value));
    };
    let kind = match component {
        SemanticComponentReference::OutsideGame { player, definition } => {
            wire::recipient_component_reference::Kind::OutsideGame(
                wire::RecipientOutsideComponent {
                    player: Some(encode_player(*player)),
                    definition: Some(encode_card_id(*definition)),
                },
            )
        }
        SemanticComponentReference::Object { object, index } => {
            wire::recipient_component_reference::Kind::Object(wire::RecipientObjectComponent {
                object: Some(crate::wire::encode_reference(&ids::reference(object)?)),
                index: *index,
            })
        }
    };
    Ok(wire::TypedValue {
        kind: Some(wire::typed_value::Kind::RecipientComponent(
            wire::RecipientComponentReference { kind: Some(kind) },
        )),
    })
}

pub(super) fn decode(value: &wire::TypedValue) -> Wired<Value> {
    if let Some(wire::typed_value::Kind::RecipientComponent(component)) = &value.kind {
        let component = match required(component.kind, "graph.effect.component")? {
            wire::recipient_component_reference::Kind::OutsideGame(value) => {
                SemanticComponentReference::OutsideGame {
                    player: decode_player(required(value.player, "graph.effect.component.player")?),
                    definition: decode_card_id(
                        value.definition,
                        "graph.effect.component.definition",
                    )?,
                }
            }
            wire::recipient_component_reference::Kind::Object(value) => {
                let object = crate::wire::decode_reference(required(
                    value.object,
                    "graph.effect.component.object",
                )?)?;
                SemanticComponentReference::Object {
                    object: ids::semantic_reference(&object)?,
                    index: value.index,
                }
            }
        };
        return Ok(TypedValue::Component(component));
    }
    decode_typed(*value)?.try_map_references(ids::semantic_reference, |_| {
        Err(invalid("graph.effect.native_component"))
    })
}
