use vizier_core::PlayerId;
use vizier_protocol::vizier::mtg::v2 as wire;

use super::{
    WireError, bounded, decode_component_id, decode_duration, decode_entity, decode_game_id,
    decode_knowledge_grant_id, decode_object_id, decode_player, decode_region_id, decode_source,
    encode_component_id, encode_duration, encode_entity, encode_game_id, encode_knowledge_grant_id,
    encode_object_id, encode_player, encode_region_id, encode_source, required,
};
use crate::state::{
    ComponentKnowledgeGrant, ControlledPlayerKnowledgeGrant, KnowledgeMask, ObjectKnowledgeGrant,
    RegionKnowledgeGrant, Timestamp, ViewerKnowledge,
};

pub(crate) fn encode_knowledge(viewer: PlayerId, value: &ViewerKnowledge) -> wire::ViewerKnowledge {
    let ViewerKnowledge {
        controlled_player_grants,
        object_grants,
        component_grants,
        region_grants,
    } = value;
    wire::ViewerKnowledge {
        viewer: Some(encode_player(viewer)),
        controlled_player_grants: controlled_player_grants
            .iter()
            .map(encode_controlled_player_grant)
            .collect(),
        object_grants: object_grants.iter().map(encode_object_grant).collect(),
        component_grants: component_grants
            .iter()
            .map(encode_component_grant)
            .collect(),
        region_grants: region_grants.iter().map(encode_region_grant).collect(),
    }
}

fn encode_controlled_player_grant(
    value: &ControlledPlayerKnowledgeGrant,
) -> wire::ControlledPlayerGrant {
    let ControlledPlayerKnowledgeGrant {
        id,
        game,
        player,
        source,
        created_at,
        duration,
    } = value;
    wire::ControlledPlayerGrant {
        id: Some(encode_knowledge_grant_id(*id)),
        game: Some(encode_game_id(*game)),
        player: Some(encode_player(*player)),
        source: Some(encode_source(source)),
        created_at: created_at.0,
        duration: Some(encode_duration(duration)),
    }
}

pub(crate) fn encode_object_grant(value: &ObjectKnowledgeGrant) -> wire::ObjectKnowledgeGrant {
    let ObjectKnowledgeGrant {
        id,
        game,
        object,
        facts,
        source,
        created_at,
        duration,
    } = value;
    wire::ObjectKnowledgeGrant {
        id: Some(encode_knowledge_grant_id(*id)),
        game: Some(encode_game_id(*game)),
        object: Some(encode_object_id(*object)),
        mask: Some(wire::KnowledgeMask {
            value: u32::from(facts.0),
        }),
        source: Some(encode_source(source)),
        created_at: created_at.0,
        duration: Some(encode_duration(duration)),
    }
}

fn encode_component_grant(value: &ComponentKnowledgeGrant) -> wire::ComponentKnowledgeGrant {
    let ComponentKnowledgeGrant {
        id,
        game,
        component,
        facts,
        source,
        created_at,
        duration,
    } = value;
    wire::ComponentKnowledgeGrant {
        id: Some(encode_knowledge_grant_id(*id)),
        game: Some(encode_game_id(*game)),
        component: Some(encode_component_id(*component)),
        mask: Some(wire::KnowledgeMask {
            value: u32::from(facts.0),
        }),
        source: Some(encode_source(source)),
        created_at: created_at.0,
        duration: Some(encode_duration(duration)),
    }
}

fn encode_region_grant(value: &RegionKnowledgeGrant) -> wire::RegionKnowledgeGrant {
    let RegionKnowledgeGrant {
        id,
        game,
        region,
        container,
        identity_epoch,
        facts,
        source,
        created_at,
        duration,
    } = value;
    wire::RegionKnowledgeGrant {
        id: Some(encode_knowledge_grant_id(*id)),
        game: Some(encode_game_id(*game)),
        region: Some(encode_region_id(*region)),
        container: container.map(encode_entity),
        identity_epoch: *identity_epoch,
        mask: Some(wire::KnowledgeMask {
            value: u32::from(facts.0),
        }),
        source: Some(encode_source(source)),
        created_at: created_at.0,
        duration: Some(encode_duration(duration)),
    }
}

pub(crate) fn decode_knowledge(
    value: wire::ViewerKnowledge,
) -> Result<(PlayerId, ViewerKnowledge), WireError> {
    bounded(
        value.controlled_player_grants.len(),
        "knowledge.controlled_player_grants",
    )?;
    bounded(value.object_grants.len(), "knowledge.object_grants")?;
    bounded(value.component_grants.len(), "knowledge.component_grants")?;
    bounded(value.region_grants.len(), "knowledge.region_grants")?;
    Ok((
        decode_player(required(value.viewer, "knowledge.viewer")?),
        ViewerKnowledge {
            controlled_player_grants: value
                .controlled_player_grants
                .into_iter()
                .map(decode_controlled_player_grant)
                .collect::<Result<_, _>>()?,
            object_grants: value
                .object_grants
                .into_iter()
                .map(decode_object_grant)
                .collect::<Result<_, _>>()?,
            component_grants: value
                .component_grants
                .into_iter()
                .map(decode_component_grant)
                .collect::<Result<_, _>>()?,
            region_grants: value
                .region_grants
                .into_iter()
                .map(decode_region_grant)
                .collect::<Result<_, _>>()?,
        },
    ))
}

fn decode_controlled_player_grant(
    value: wire::ControlledPlayerGrant,
) -> Result<ControlledPlayerKnowledgeGrant, WireError> {
    Ok(ControlledPlayerKnowledgeGrant {
        id: decode_knowledge_grant_id(value.id, "knowledge.controlled.id")?,
        game: decode_game_id(value.game, "game")?,
        player: decode_player(required(value.player, "knowledge.controlled.player")?),
        source: decode_source(required(value.source, "knowledge.controlled.source")?)?,
        created_at: Timestamp(value.created_at),
        duration: decode_duration(required(value.duration, "knowledge.controlled.duration")?)?,
    })
}

pub(crate) fn decode_object_grant(
    value: wire::ObjectKnowledgeGrant,
) -> Result<ObjectKnowledgeGrant, WireError> {
    Ok(ObjectKnowledgeGrant {
        id: decode_knowledge_grant_id(value.id, "knowledge.object.id")?,
        game: decode_game_id(value.game, "game")?,
        object: decode_object_id(required(value.object, "knowledge.object.object")?)?,
        facts: decode_mask(value.mask, "knowledge.object.mask")?,
        source: decode_source(required(value.source, "knowledge.object.source")?)?,
        created_at: Timestamp(value.created_at),
        duration: decode_duration(required(value.duration, "knowledge.object.duration")?)?,
    })
}

fn decode_component_grant(
    value: wire::ComponentKnowledgeGrant,
) -> Result<ComponentKnowledgeGrant, WireError> {
    Ok(ComponentKnowledgeGrant {
        id: decode_knowledge_grant_id(value.id, "knowledge.component.id")?,
        game: decode_game_id(value.game, "game")?,
        component: decode_component_id(value.component, "knowledge.component.component")?,
        facts: decode_mask(value.mask, "knowledge.component.mask")?,
        source: decode_source(required(value.source, "knowledge.component.source")?)?,
        created_at: Timestamp(value.created_at),
        duration: decode_duration(required(value.duration, "knowledge.component.duration")?)?,
    })
}

fn decode_region_grant(
    value: wire::RegionKnowledgeGrant,
) -> Result<RegionKnowledgeGrant, WireError> {
    Ok(RegionKnowledgeGrant {
        id: decode_knowledge_grant_id(value.id, "knowledge.region.id")?,
        game: decode_game_id(value.game, "game")?,
        region: decode_region_id(value.region, "knowledge.region.region")?,
        container: value.container.map(decode_entity).transpose()?,
        identity_epoch: value.identity_epoch,
        facts: decode_mask(value.mask, "knowledge.region.mask")?,
        source: decode_source(required(value.source, "knowledge.region.source")?)?,
        created_at: Timestamp(value.created_at),
        duration: decode_duration(required(value.duration, "knowledge.region.duration")?)?,
    })
}

fn decode_mask(
    value: Option<wire::KnowledgeMask>,
    field: &'static str,
) -> Result<KnowledgeMask, WireError> {
    u16::try_from(required(value, field)?.value)
        .map(KnowledgeMask)
        .map_err(|_| WireError::new(super::WireErrorKind::OutOfRange, field))
}
