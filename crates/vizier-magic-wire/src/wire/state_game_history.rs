use super::{
    BTreeMap, EventSeq, MatchId, WireError, bounded, core, decode_complete, decode_entity,
    decode_game_id, decode_instance, decode_parent, decode_player, decode_team_id, dense,
    encode_complete, encode_entity, encode_game_id, encode_parent, encode_player, encode_team_id,
    required, wire,
};
use crate::state::{
    GameInstanceHistory, GameInstanceRecord, GameInstances, HistoricalFlow, HistoricalRegion,
};
use crate::wire::{decode_turn_id, encode_turn_id};

pub(super) fn encode_history(value: &GameInstanceHistory) -> wire::GameInstanceHistory {
    let GameInstanceHistory {
        id,
        parent,
        completed_at,
        retired_at,
        outcomes,
        reason,
        players,
        teams,
        regions,
        flows,
        // Retired records stay in the flat state record list; decode reloads them here.
        record_payloads: _,
    } = value;
    wire::GameInstanceHistory {
        id: Some(encode_game_id(*id)),
        parent: Some(encode_parent(parent)),
        completion: Some(encode_complete(*completed_at, outcomes, *reason)),
        retired_at: Some(core::EventSeq {
            value: retired_at.0,
        }),
        players: players.iter().copied().map(encode_player).collect(),
        teams: teams.iter().copied().map(encode_team_id).collect(),
        regions: regions
            .values()
            .iter()
            .map(
                |HistoricalRegion {
                     kind,
                     scope,
                     containers,
                 }| wire::HistoricalRegion {
                    kind: crate::wire::encode_zone(*kind),
                    scope: Some(crate::wire::encode_region_scope(*scope)),
                    containers: containers.iter().copied().map(encode_entity).collect(),
                },
            )
            .collect(),
        flows: flows
            .iter()
            .map(|HistoricalFlow { id, last_turn }| wire::HistoricalFlow {
                id: Some(encode_entity(*id)),
                last_turn: Some(encode_turn_id(*last_turn)),
            })
            .collect(),
    }
}

fn decode_history(value: wire::GameInstanceHistory) -> Result<GameInstanceHistory, WireError> {
    for (size, field) in [
        (value.players.len(), "history.players"),
        (value.teams.len(), "history.teams"),
        (value.regions.len(), "history.regions"),
        (value.flows.len(), "history.flows"),
    ] {
        bounded(size, field)?;
    }
    let (completed_at, outcomes, reason) =
        decode_complete(required(value.completion, "history.completion")?)?;
    Ok(GameInstanceHistory {
        record_payloads: crate::state::GameRecordStore::default(),
        id: decode_game_id(value.id, "history.id")?,
        parent: decode_parent(required(value.parent, "history.parent")?)?,
        completed_at,
        retired_at: EventSeq(required(value.retired_at, "history.retired_at")?.value),
        outcomes,
        reason,
        players: value.players.into_iter().map(decode_player).collect(),
        teams: value
            .teams
            .into_iter()
            .map(|id| decode_team_id(Some(id), "history.teams"))
            .collect::<Result<_, _>>()?,
        regions: dense(
            value
                .regions
                .into_iter()
                .map(|region| {
                    bounded(region.containers.len(), "history.containers")?;
                    Ok(HistoricalRegion {
                        kind: crate::wire::decode_zone(region.kind)?,
                        scope: crate::wire::decode_region_scope(required(
                            region.scope,
                            "history.region.scope",
                        )?)?,
                        containers: region
                            .containers
                            .into_iter()
                            .map(decode_entity)
                            .collect::<Result<_, _>>()?,
                    })
                })
                .collect::<Result<_, WireError>>()?,
            "history.regions",
        )?,
        flows: value
            .flows
            .into_iter()
            .map(|flow| {
                Ok(HistoricalFlow {
                    id: decode_entity(required(flow.id, "history.flow.id")?)?,
                    last_turn: decode_turn_id(flow.last_turn, "history.flow.last_turn")?,
                })
            })
            .collect::<Result<_, _>>()?,
    })
}

pub(super) fn decode_instances(
    live: Vec<wire::GameInstanceState>,
    retired: Vec<wire::GameInstanceHistory>,
    match_id: MatchId,
) -> Result<GameInstances, WireError> {
    let mut records = BTreeMap::new();
    let live = live
        .into_iter()
        .map(|value| decode_instance(value, match_id).map(GameInstanceRecord::live));
    let retired = retired
        .into_iter()
        .map(|value| decode_history(value).map(|h| GameInstanceRecord::Retired(Box::new(h))));
    for record in live.chain(retired) {
        let record = record?;
        if records.insert(record.id(), record).is_some() {
            return Err(WireError::new(
                super::super::WireErrorKind::DuplicateKey,
                "instances",
            ));
        }
    }
    GameInstances::from_records(records.into_values().collect())
        .ok_or_else(|| WireError::new(super::super::WireErrorKind::CollectionTooLarge, "instances"))
}
