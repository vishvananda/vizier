#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    ManaColor, VisibleCard, VisibleMagicPlayer, VisibleMana, VisiblePermanent,
    VisiblePermanentDefinition, VisibleStackObject, VisibleTarget, VisibleVariable, WireError,
    WireErrorKind, core, decode_card_id, decode_player, decode_token_id, encode_card_id,
    encode_player, encode_token_id, required, wire,
};
use crate::VisibleStackObjectKind;

pub(in crate::wire) fn encode_visible_target(value: VisibleTarget) -> wire::ViewerTarget {
    use wire::viewer_target::Kind;
    wire::ViewerTarget {
        kind: Some(match value {
            VisibleTarget::Player(value) => Kind::Player(encode_player(value)),
            VisibleTarget::Handle(value) => Kind::Object(core::ViewHandle { value }),
            VisibleTarget::Team(value) => Kind::Team(wire::TeamId { value }),
        }),
    }
}
pub(in crate::wire) fn decode_visible_target(
    value: wire::ViewerTarget,
) -> Result<VisibleTarget, WireError> {
    use wire::viewer_target::Kind;
    match required(value.kind, "visible_target.kind")? {
        Kind::Player(value) => Ok(VisibleTarget::Player(decode_player(value))),
        Kind::Object(value) => Ok(VisibleTarget::Handle(value.value)),
        Kind::Team(value) => Ok(VisibleTarget::Team(value.value)),
    }
}

pub(in crate::wire) fn encode_visible_player(value: &VisibleMagicPlayer) -> wire::VisiblePlayer {
    wire::VisiblePlayer {
        player: Some(encode_player(value.id)),
        dungeon: (value.dungeon.visit.is_some() || !value.dungeon.completed.is_empty())
            .then(|| super::super::client_venture::encode_progress(&value.dungeon)),
        life: value.life,
        monarch: value.monarch,
        speed: u32::from(value.speed),
        speed_increase_triggered: value.speed_increase_triggered,
        hand_size: value.hand_size,
        hand: value
            .hand
            .iter()
            .map(|value| wire::VisibleCard {
                lineage: value.lineage,
                handle: Some(core::ViewHandle {
                    value: value.handle,
                }),
                definition: Some(encode_card_id(value.definition)),
                printing_id: None,
                finish_id: None,
                owner: Some(encode_player(value.owner)),
            })
            .collect(),
        library_size: value.library_size,
        graveyard_definitions: value
            .graveyard
            .iter()
            .copied()
            .map(encode_card_id)
            .collect(),
        mana: Some(wire::VisibleMana {
            white: value.mana.white,
            blue: value.mana.blue,
            black: value.mana.black,
            red: value.mana.red,
            green: value.mana.green,
            colorless: value.mana.colorless,
            unlimited: value.mana.unlimited,
        }),
    }
}
pub(in crate::wire) fn decode_visible_player(
    value: wire::VisiblePlayer,
) -> Result<VisibleMagicPlayer, WireError> {
    let mana = required(value.mana, "visible_player.mana")?;
    Ok(VisibleMagicPlayer {
        id: decode_player(required(value.player, "visible_player.id")?),
        dungeon: value
            .dungeon
            .map(super::super::client_venture::decode_progress)
            .transpose()?
            .unwrap_or_default(),
        life: value.life,
        monarch: value.monarch,
        speed: super::super::speed::decode_visible_speed(
            value.speed,
            value.speed_increase_triggered,
        )?,
        speed_increase_triggered: value.speed_increase_triggered,
        hand_size: value.hand_size,
        hand: value
            .hand
            .into_iter()
            .map(|value| {
                Ok(VisibleCard {
                    lineage: value.lineage,
                    handle: required(value.handle, "visible_card.handle")?.value,
                    definition: decode_card_id(value.definition, "visible_card.definition")?,
                    owner: decode_player(required(value.owner, "visible_card.owner")?),
                })
            })
            .collect::<Result<_, WireError>>()?,
        library_size: value.library_size,
        graveyard: value
            .graveyard_definitions
            .into_iter()
            .map(|value| decode_card_id(Some(value), "visible_player.graveyard"))
            .collect::<Result<_, _>>()?,
        mana: VisibleMana {
            white: mana.white,
            blue: mana.blue,
            black: mana.black,
            red: mana.red,
            green: mana.green,
            colorless: mana.colorless,
            unlimited: mana.unlimited,
        },
    })
}
pub(in crate::wire) fn encode_visible_permanent(
    value: &VisiblePermanent,
) -> wire::VisiblePermanent {
    let (definition, token_definition) = match value.definition {
        VisiblePermanentDefinition::Card(definition) => (Some(encode_card_id(definition)), None),
        VisiblePermanentDefinition::Token(definition) => (None, Some(encode_token_id(definition))),
        VisiblePermanentDefinition::FaceDown => (None, None),
    };
    wire::VisiblePermanent {
        lineage: value.lineage,
        handle: Some(core::ViewHandle {
            value: value.handle,
        }),
        definition,
        controller: Some(encode_player(value.controller)),
        tapped: value.tapped,
        damage: value.damage,
        power: value.power,
        toughness: value.toughness,
        token_definition,
        face_down: value.face_down,
        colors: value
            .colors
            .iter()
            .copied()
            .map(encode_visible_color)
            .collect(),
        printing_id: None,
        finish_id: None,
        owner: Some(encode_player(value.owner)),
    }
}
pub(in crate::wire) fn decode_visible_permanent(
    value: wire::VisiblePermanent,
) -> Result<VisiblePermanent, WireError> {
    Ok(VisiblePermanent {
        lineage: value.lineage,
        handle: required(value.handle, "permanent.handle")?.value,
        definition: match (value.definition, value.token_definition) {
            (Some(definition), None) => VisiblePermanentDefinition::Card(decode_card_id(
                Some(definition),
                "permanent.definition",
            )?),
            (None, Some(definition)) => VisiblePermanentDefinition::Token(decode_token_id(
                Some(definition),
                "permanent.token_definition",
            )?),
            (None, None) if value.face_down => VisiblePermanentDefinition::FaceDown,
            _ => {
                return Err(WireError::new(
                    WireErrorKind::InvalidContentReference,
                    "permanent.definition",
                ));
            }
        },
        controller: decode_player(required(value.controller, "permanent.controller")?),
        owner: decode_player(required(value.owner, "permanent.owner")?),
        tapped: value.tapped,
        damage: value.damage,
        power: value.power,
        toughness: value.toughness,
        face_down: value.face_down,
        colors: value
            .colors
            .into_iter()
            .map(decode_visible_color)
            .collect::<Result<_, _>>()?,
    })
}
pub(in crate::wire) fn encode_visible_stack(
    value: &VisibleStackObject,
) -> wire::VisibleStackObject {
    wire::VisibleStackObject {
        entered_at: value.entered_at,
        split_face_index: value.split_face_index,
        object_kind: value.object_kind.map(encode_stack_kind),
        source: value.source.map(|value| core::ViewHandle { value }),
        source_definition: value.source_definition.map(encode_card_id),
        lineage: value.lineage,
        handle: Some(core::ViewHandle {
            value: value.handle,
        }),
        controller: Some(encode_player(value.controller)),
        definition: value.definition.map(encode_card_id),
        targets: value
            .targets
            .iter()
            .copied()
            .map(encode_visible_target)
            .collect(),
        variables: value
            .variables
            .iter()
            .map(|variable| wire::VariableSelection {
                variable: Some(wire::VariableId {
                    value: variable.id.0,
                }),
                value: variable.value.get(),
            })
            .collect(),
        face_down: value.face_down,
        rules_text: value
            .rules_text
            .iter()
            .map(super::super::client_projection::encode_rules_text_block)
            .collect(),
        rules_text_complete: value.rules_text_complete,
        colors: value
            .colors
            .iter()
            .copied()
            .map(encode_visible_color)
            .collect(),
        printing_id: None,
        finish_id: None,
        owner: Some(encode_player(value.owner)),
    }
}
pub(in crate::wire) fn decode_visible_stack(
    value: wire::VisibleStackObject,
) -> Result<VisibleStackObject, WireError> {
    Ok(VisibleStackObject {
        entered_at: value.entered_at,
        split_face_index: value.split_face_index,
        object_kind: value.object_kind.map(decode_stack_kind).transpose()?,
        source: value.source.map(|source| source.value),
        source_definition: value
            .source_definition
            .map(|definition| decode_card_id(Some(definition), "stack.source_definition"))
            .transpose()?,
        lineage: value.lineage,
        handle: required(value.handle, "stack.handle")?.value,
        controller: decode_player(required(value.controller, "stack.controller")?),
        owner: decode_player(required(value.owner, "stack.owner")?),
        definition: value
            .definition
            .map(|value| decode_card_id(Some(value), "stack.definition"))
            .transpose()?,
        targets: value
            .targets
            .into_iter()
            .map(decode_visible_target)
            .collect::<Result<_, _>>()?,
        variables: value
            .variables
            .into_iter()
            .map(|variable| {
                Ok(VisibleVariable {
                    id: crate::state::VariableId(
                        required(variable.variable, "stack.variable")?.value,
                    ),
                    value: crate::state::GameInt::new(variable.value),
                })
            })
            .collect::<Result<_, WireError>>()?,
        face_down: value.face_down,
        rules_text: value
            .rules_text
            .into_iter()
            .map(super::super::client_projection::decode_rules_text_block)
            .collect::<Result<_, _>>()?,
        rules_text_complete: value.rules_text_complete,
        colors: value
            .colors
            .into_iter()
            .map(decode_visible_color)
            .collect::<Result<_, _>>()?,
    })
}

const fn encode_stack_kind(value: VisibleStackObjectKind) -> i32 {
    match value {
        VisibleStackObjectKind::Spell => wire::StackObjectKind::StackObjectSpell as i32,
        VisibleStackObjectKind::ActivatedAbility => {
            wire::StackObjectKind::StackObjectActivatedAbility as i32
        }
        VisibleStackObjectKind::TriggeredAbility => {
            wire::StackObjectKind::StackObjectTriggeredAbility as i32
        }
        VisibleStackObjectKind::ReflexiveTriggeredAbility => {
            wire::StackObjectKind::StackObjectReflexiveTriggeredAbility as i32
        }
    }
}

fn decode_stack_kind(value: i32) -> Result<VisibleStackObjectKind, WireError> {
    match wire::StackObjectKind::try_from(value).ok() {
        Some(wire::StackObjectKind::StackObjectSpell) => Ok(VisibleStackObjectKind::Spell),
        Some(wire::StackObjectKind::StackObjectActivatedAbility) => {
            Ok(VisibleStackObjectKind::ActivatedAbility)
        }
        Some(wire::StackObjectKind::StackObjectTriggeredAbility) => {
            Ok(VisibleStackObjectKind::TriggeredAbility)
        }
        Some(wire::StackObjectKind::StackObjectReflexiveTriggeredAbility) => {
            Ok(VisibleStackObjectKind::ReflexiveTriggeredAbility)
        }
        _ => Err(WireError::new(
            WireErrorKind::UnknownEnum,
            "stack.object_kind",
        )),
    }
}

const fn encode_visible_color(value: ManaColor) -> i32 {
    match value {
        ManaColor::White => wire::Color::White as i32,
        ManaColor::Blue => wire::Color::Blue as i32,
        ManaColor::Black => wire::Color::Black as i32,
        ManaColor::Red => wire::Color::Red as i32,
        ManaColor::Green => wire::Color::Green as i32,
        ManaColor::Colorless => wire::Color::Unspecified as i32,
    }
}

fn decode_visible_color(value: i32) -> Result<ManaColor, WireError> {
    match wire::Color::try_from(value)
        .map_err(|_| WireError::new(WireErrorKind::UnknownEnum, "visible.color"))?
    {
        wire::Color::White => Ok(ManaColor::White),
        wire::Color::Blue => Ok(ManaColor::Blue),
        wire::Color::Black => Ok(ManaColor::Black),
        wire::Color::Red => Ok(ManaColor::Red),
        wire::Color::Green => Ok(ManaColor::Green),
        wire::Color::Unspecified => {
            Err(WireError::new(WireErrorKind::UnknownEnum, "visible.color"))
        }
    }
}
