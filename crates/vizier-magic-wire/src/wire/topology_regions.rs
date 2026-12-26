#![forbid(clippy::wildcard_enum_match_arm)]
#[cfg(test)]
#[path = "topology_paradox_tests.rs"]
pub(crate) mod paradox_tests;
#[cfg(test)]
#[path = "topology_upkeep_history_tests.rs"]
pub(crate) mod upkeep_history_tests;
use super::{
    ArenaSlotSnapshot, DecisionAuthority, EventSeq, GenerationalArena, PlayerParticipation,
    PlayerRegions, PlayerState, PlayerTurnUsage, RegionContainerState, RegionOrder, RegionScope,
    RegionState, TeamParticipation, TeamState, VisibilityPolicy, WireError, ZoneKind, core,
    decode_component_id, decode_counters, decode_designation, decode_end_reason, decode_entity,
    decode_mana, decode_object_id, decode_player, decode_reference, decode_region_id,
    decode_team_id, decode_turn_id, encode_component_id, encode_counters, encode_designation,
    encode_end_reason, encode_entity, encode_mana, encode_object_id, encode_player,
    encode_reference, encode_region_id, encode_team_id, encode_turn_id, required, wire,
};

pub(crate) fn encode_region(value: &RegionState) -> wire::RegionState {
    let RegionState {
        id,
        kind,
        scope,
        order,
        visibility,
        loose_objects,
        containers,
        identity_epoch,
    } = value;
    let containers = containers.snapshot();
    wire::RegionState {
        id: Some(encode_region_id(*id)),
        kind: encode_zone(*kind),
        scope: Some(encode_region_scope(*scope)),
        order: encode_region_order(*order),
        visibility: encode_visibility(*visibility),
        loose_objects: loose_objects
            .iter()
            .copied()
            .map(encode_object_id)
            .collect(),
        container_slots: containers
            .slots
            .into_iter()
            .map(|slot| match slot {
                ArenaSlotSnapshot::Vacant { generation } => wire::RegionContainerSlot {
                    generation,
                    value: None,
                },
                ArenaSlotSnapshot::Occupied { generation, value } => wire::RegionContainerSlot {
                    generation,
                    value: Some(encode_container(&value)),
                },
            })
            .collect(),
        container_free: containers.free,
        identity_epoch: *identity_epoch,
    }
}

pub(crate) fn decode_region(value: wire::RegionState) -> Result<RegionState, WireError> {
    let slots = value
        .container_slots
        .into_iter()
        .map(|slot| match slot.value {
            Some(value) => decode_container(value).map(|value| ArenaSlotSnapshot::Occupied {
                generation: slot.generation,
                value,
            }),
            None => Ok(ArenaSlotSnapshot::Vacant {
                generation: slot.generation,
            }),
        })
        .collect::<Result<_, _>>()?;
    Ok(RegionState {
        id: decode_region_id(value.id, "region.id")?,
        kind: decode_zone(value.kind)?,
        scope: decode_region_scope(required(value.scope, "region.scope")?)?,
        order: decode_region_order(value.order)?,
        visibility: decode_visibility(value.visibility)?,
        loose_objects: value
            .loose_objects
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        containers: GenerationalArena::from_snapshot(vizier_core::GenerationalArenaSnapshot {
            slots,
            free: value.container_free,
        })
        .map_err(|_| {
            WireError::new(
                super::super::WireErrorKind::InvalidArena,
                "region.containers",
            )
        })?,
        identity_epoch: value.identity_epoch,
    })
}

pub(crate) fn encode_container(value: &RegionContainerState) -> wire::RegionContainerState {
    let RegionContainerState {
        id,
        kind,
        order,
        visibility,
        objects,
        identity_epoch,
    } = value;
    wire::RegionContainerState {
        id: Some(encode_entity(*id)),
        kind: encode_container_kind(*kind),
        order: encode_region_order(*order),
        visibility: encode_visibility(*visibility),
        objects: objects.iter().copied().map(encode_object_id).collect(),
        identity_epoch: *identity_epoch,
    }
}

pub(crate) fn decode_container(
    value: wire::RegionContainerState,
) -> Result<RegionContainerState, WireError> {
    Ok(RegionContainerState {
        id: decode_entity(required(value.id, "container.id")?)?,
        kind: decode_container_kind(value.kind)?,
        order: decode_region_order(value.order)?,
        visibility: decode_visibility(value.visibility)?,
        objects: value
            .objects
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        identity_epoch: value.identity_epoch,
    })
}

pub(crate) fn encode_region_scope(value: RegionScope) -> wire::RegionScope {
    use wire::region_scope::Kind;
    wire::RegionScope {
        kind: Some(match value {
            RegionScope::Shared => Kind::Shared(wire::Empty {}),
            RegionScope::Player(value) => Kind::Player(encode_player(value)),
            RegionScope::Team(value) => Kind::Team(encode_team_id(value)),
            RegionScope::Flow(value) => Kind::Flow(encode_entity(value)),
        }),
    }
}

pub(crate) fn decode_region_scope(value: wire::RegionScope) -> Result<RegionScope, WireError> {
    use wire::region_scope::Kind;
    match required(value.kind, "region_scope.kind")? {
        Kind::Shared(_) => Ok(RegionScope::Shared),
        Kind::Player(value) => Ok(RegionScope::Player(decode_player(value))),
        Kind::Team(value) => Ok(RegionScope::Team(decode_team_id(
            Some(value),
            "region_scope.team",
        )?)),
        Kind::Flow(value) => decode_entity(value).map(RegionScope::Flow),
    }
}

// Kept explicit so additions force a reviewed stable tag assignment.
pub(crate) fn encode_zone(value: ZoneKind) -> i32 {
    match value {
        ZoneKind::Library => wire::ZoneKind::Library as i32,
        ZoneKind::Hand => wire::ZoneKind::Hand as i32,
        ZoneKind::Graveyard => wire::ZoneKind::Graveyard as i32,
        ZoneKind::Battlefield => wire::ZoneKind::Battlefield as i32,
        ZoneKind::Stack => wire::ZoneKind::Stack as i32,
        ZoneKind::Exile => wire::ZoneKind::Exile as i32,
        ZoneKind::Command => wire::ZoneKind::Command as i32,
        ZoneKind::Ante => wire::ZoneKind::Ante as i32,
    }
}
pub(crate) fn decode_zone(value: i32) -> Result<ZoneKind, WireError> {
    match wire::ZoneKind::try_from(value) {
        Ok(wire::ZoneKind::Library) => Ok(ZoneKind::Library),
        Ok(wire::ZoneKind::Hand) => Ok(ZoneKind::Hand),
        Ok(wire::ZoneKind::Graveyard) => Ok(ZoneKind::Graveyard),
        Ok(wire::ZoneKind::Battlefield) => Ok(ZoneKind::Battlefield),
        Ok(wire::ZoneKind::Stack) => Ok(ZoneKind::Stack),
        Ok(wire::ZoneKind::Exile) => Ok(ZoneKind::Exile),
        Ok(wire::ZoneKind::Command) => Ok(ZoneKind::Command),
        Ok(wire::ZoneKind::Ante) => Ok(ZoneKind::Ante),
        Ok(wire::ZoneKind::Unspecified) | Err(_) => Err(WireError::new(
            super::super::WireErrorKind::UnknownEnum,
            "region.kind",
        )),
    }
}
pub(crate) fn encode_region_order(value: RegionOrder) -> i32 {
    match value {
        RegionOrder::Unordered => wire::RegionOrder::Unordered as i32,
        RegionOrder::TopAtEnd => wire::RegionOrder::TopAtEnd as i32,
        RegionOrder::TopAtStart => wire::RegionOrder::TopAtStart as i32,
        RegionOrder::Cyclic => wire::RegionOrder::Cyclic as i32,
    }
}
pub(crate) fn decode_region_order(value: i32) -> Result<RegionOrder, WireError> {
    match wire::RegionOrder::try_from(value) {
        Ok(wire::RegionOrder::Unordered) => Ok(RegionOrder::Unordered),
        Ok(wire::RegionOrder::TopAtEnd) => Ok(RegionOrder::TopAtEnd),
        Ok(wire::RegionOrder::TopAtStart) => Ok(RegionOrder::TopAtStart),
        Ok(wire::RegionOrder::Cyclic) => Ok(RegionOrder::Cyclic),
        Ok(wire::RegionOrder::Unspecified) | Err(_) => Err(WireError::new(
            super::super::WireErrorKind::UnknownEnum,
            "region.order",
        )),
    }
}
pub(crate) fn encode_visibility(value: VisibilityPolicy) -> i32 {
    match value {
        VisibilityPolicy::Public => wire::VisibilityPolicy::Public as i32,
        VisibilityPolicy::OwnerOnly => wire::VisibilityPolicy::OwnerOnly as i32,
        VisibilityPolicy::Hidden => wire::VisibilityPolicy::Hidden as i32,
        VisibilityPolicy::TopPublic => wire::VisibilityPolicy::TopPublic as i32,
    }
}
pub(crate) fn decode_visibility(value: i32) -> Result<VisibilityPolicy, WireError> {
    match wire::VisibilityPolicy::try_from(value) {
        Ok(wire::VisibilityPolicy::Public) => Ok(VisibilityPolicy::Public),
        Ok(wire::VisibilityPolicy::OwnerOnly) => Ok(VisibilityPolicy::OwnerOnly),
        Ok(wire::VisibilityPolicy::Hidden) => Ok(VisibilityPolicy::Hidden),
        Ok(wire::VisibilityPolicy::TopPublic) => Ok(VisibilityPolicy::TopPublic),
        Ok(wire::VisibilityPolicy::Unspecified) | Err(_) => Err(WireError::new(
            super::super::WireErrorKind::UnknownEnum,
            "region.visibility",
        )),
    }
}
pub(crate) fn encode_container_kind(value: crate::state::RegionContainerKind) -> i32 {
    match value {
        crate::state::RegionContainerKind::PlanarDeck => {
            wire::RegionContainerKind::PlanarDeck as i32
        }
        crate::state::RegionContainerKind::SchemeDeck => {
            wire::RegionContainerKind::SchemeDeck as i32
        }
        crate::state::RegionContainerKind::AttractionDeck => {
            wire::RegionContainerKind::AttractionDeck as i32
        }
        crate::state::RegionContainerKind::FaceDownGroup => {
            wire::RegionContainerKind::FaceDownGroup as i32
        }
        crate::state::RegionContainerKind::Sprocket => wire::RegionContainerKind::Sprocket as i32,
    }
}
pub(crate) fn decode_container_kind(
    value: i32,
) -> Result<crate::state::RegionContainerKind, WireError> {
    match wire::RegionContainerKind::try_from(value) {
        Ok(wire::RegionContainerKind::PlanarDeck) => {
            Ok(crate::state::RegionContainerKind::PlanarDeck)
        }
        Ok(wire::RegionContainerKind::SchemeDeck) => {
            Ok(crate::state::RegionContainerKind::SchemeDeck)
        }
        Ok(wire::RegionContainerKind::AttractionDeck) => {
            Ok(crate::state::RegionContainerKind::AttractionDeck)
        }
        Ok(wire::RegionContainerKind::FaceDownGroup) => {
            Ok(crate::state::RegionContainerKind::FaceDownGroup)
        }
        Ok(wire::RegionContainerKind::Sprocket) => Ok(crate::state::RegionContainerKind::Sprocket),
        Ok(wire::RegionContainerKind::Unspecified) | Err(_) => Err(WireError::new(
            super::super::WireErrorKind::UnknownEnum,
            "container.kind",
        )),
    }
}

pub(crate) fn encode_player_state(value: &PlayerState) -> wire::PlayerState {
    let PlayerState {
        id,
        participation,
        starting_life,
        speed,
        life,
        counters,
        designations,
        unlimited_mana,
        mana,
        regions,
        outside_game,
        turn_usage,
        failed_draw_attempts,
        opening_hand,
    } = value;
    wire::PlayerState {
        id: Some(encode_player(*id)),
        participation: Some(encode_participation(participation)),
        starting_life: starting_life.get(),
        life: life.get(),
        speed: Some(super::speed::encode_speed(*speed)),
        counters: encode_counters(counters),
        designations: designations.iter().map(encode_designation).collect(),
        unlimited_mana: *unlimited_mana,
        mana: mana.iter().map(encode_mana).collect(),
        library_region: Some(encode_region_id(regions.library)),
        hand_region: Some(encode_region_id(regions.hand)),
        graveyard_region: Some(encode_region_id(regions.graveyard)),
        outside_game_components: outside_game
            .iter()
            .copied()
            .map(encode_component_id)
            .collect(),
        turn_usage: Some(encode_turn_usage(turn_usage)),
        failed_draw_attempts: *failed_draw_attempts,
        opening_hand: Some(encode_opening_hand(*opening_hand)),
    }
}

pub(crate) fn decode_player_state(value: wire::PlayerState) -> Result<PlayerState, WireError> {
    Ok(PlayerState {
        id: decode_player(required(value.id, "player.id")?),
        participation: decode_participation(required(
            value.participation,
            "player.participation",
        )?)?,
        life: value.life.into(),
        speed: super::speed::decode_speed(required(value.speed, "player.speed")?)?,
        starting_life: value.starting_life.into(),
        counters: decode_counters(value.counters)?,
        designations: value
            .designations
            .into_iter()
            .map(decode_designation)
            .collect::<Result<_, _>>()?,
        unlimited_mana: value.unlimited_mana,
        mana: value
            .mana
            .into_iter()
            .map(decode_mana)
            .collect::<Result<_, _>>()?,
        regions: PlayerRegions {
            library: decode_region_id(value.library_region, "player.library_region")?,
            hand: decode_region_id(value.hand_region, "player.hand_region")?,
            graveyard: decode_region_id(value.graveyard_region, "player.graveyard_region")?,
        },
        outside_game: value
            .outside_game_components
            .into_iter()
            .map(|value| decode_component_id(Some(value), "player.outside_game_components"))
            .collect::<Result<_, _>>()?,
        turn_usage: decode_turn_usage(required(value.turn_usage, "player.turn_usage")?)?,
        failed_draw_attempts: value.failed_draw_attempts,
        opening_hand: decode_opening_hand(required(value.opening_hand, "player.opening_hand")?)?,
    })
}

pub(crate) fn encode_opening_hand(value: crate::state::OpeningHandState) -> wire::OpeningHandState {
    use crate::state::OpeningHandStatus;
    let crate::state::OpeningHandState {
        starting_size,
        free_mulligans,
        mulligans_taken,
        status,
    } = value;
    wire::OpeningHandState {
        starting_size,
        free_mulligans,
        mulligans_taken,
        status: match status {
            OpeningHandStatus::ChoosingStartingPlayer => 6,
            OpeningHandStatus::Deciding => 1,
            OpeningHandStatus::Kept => 2,
            OpeningHandStatus::MulliganDeclared => 3,
            OpeningHandStatus::Bottoming => 4,
            OpeningHandStatus::PregameFinished => 5,
        },
    }
}

pub(crate) fn decode_opening_hand(
    value: wire::OpeningHandState,
) -> Result<crate::state::OpeningHandState, WireError> {
    use crate::state::{OpeningHandState, OpeningHandStatus};
    let state = OpeningHandState {
        starting_size: value.starting_size,
        free_mulligans: value.free_mulligans,
        mulligans_taken: value.mulligans_taken,
        status: match value.status {
            6 => OpeningHandStatus::ChoosingStartingPlayer,
            1 => OpeningHandStatus::Deciding,
            2 => OpeningHandStatus::Kept,
            3 => OpeningHandStatus::MulliganDeclared,
            4 => OpeningHandStatus::Bottoming,
            5 => OpeningHandStatus::PregameFinished,
            _ => {
                return Err(WireError::new(
                    super::super::WireErrorKind::UnknownTag,
                    "opening_hand.status",
                ));
            }
        },
    };
    if !state.is_valid() {
        return Err(WireError::new(
            super::super::WireErrorKind::InvalidDomain,
            "opening_hand.counts",
        ));
    }
    Ok(state)
}

pub(crate) fn encode_turn_usage(value: &PlayerTurnUsage) -> wire::PlayerTurnUsage {
    let PlayerTurnUsage {
        turn,
        lands_played,
        cards_drawn,
        drew_in_draw_step,
        would_draw,
        spells_cast,
        previous_turn_spells_cast,
        nonhand_spells_cast,
        qualified_spells_cast,
        attacks_declared,
    } = value;
    wire::PlayerTurnUsage {
        turn: Some(encode_turn_id(*turn)),
        lands_played: lands_played.get(),
        cards_drawn: cards_drawn.get(),
        drew_in_draw_step: *drew_in_draw_step,
        would_draw: *would_draw,
        spells_cast: spells_cast.get(),
        previous_turn_spells_cast: previous_turn_spells_cast.get(),
        nonhand_spells_cast: nonhand_spells_cast.get(),
        qualified_spells_cast: encode_qualified_casts(qualified_spells_cast),
        attacks_declared: attacks_declared.get(),
    }
}
pub(crate) fn decode_turn_usage(
    value: wire::PlayerTurnUsage,
) -> Result<PlayerTurnUsage, WireError> {
    Ok(PlayerTurnUsage {
        turn: decode_turn_id(value.turn, "player_turn_usage.turn")?,
        lands_played: value.lands_played.into(),
        cards_drawn: value.cards_drawn.into(),
        drew_in_draw_step: value.drew_in_draw_step,
        would_draw: value.would_draw,
        spells_cast: value.spells_cast.into(),
        previous_turn_spells_cast: value.previous_turn_spells_cast.into(),
        nonhand_spells_cast: value.nonhand_spells_cast.into(),
        qualified_spells_cast: decode_qualified_casts(
            value.qualified_spells_cast,
            value.spells_cast,
        )?,
        attacks_declared: value.attacks_declared.into(),
    })
}

pub(crate) fn encode_qualified_casts(
    counts: &[vizier_core::CheckedI64; vizier_content_magic::SpellCastQualifier::ALL.len()],
) -> Vec<wire::QualifiedSpellCastCount> {
    vizier_content_magic::SpellCastQualifier::ALL
        .into_iter()
        .filter_map(|qualifier| {
            let count = counts[qualifier.index()].get();
            (count != 0).then_some(wire::QualifiedSpellCastCount {
                qualifier: u32::from(qualifier.tag()),
                count,
            })
        })
        .collect()
}

pub(crate) fn decode_qualified_casts(
    rows: Vec<wire::QualifiedSpellCastCount>,
    total: i64,
) -> Result<[vizier_core::CheckedI64; vizier_content_magic::SpellCastQualifier::ALL.len()], WireError>
{
    use vizier_content_magic::SpellCastQualifier;
    let invalid = || {
        WireError::new(
            super::super::WireErrorKind::InvalidDomain,
            "player_turn_usage.qualified_spells_cast",
        )
    };
    let mut counts = [vizier_core::CheckedI64::ZERO; SpellCastQualifier::ALL.len()];
    let mut previous = 0;
    for row in rows {
        let qualifier = u8::try_from(row.qualifier)
            .ok()
            .and_then(SpellCastQualifier::from_tag)
            .ok_or_else(invalid)?;
        if row.qualifier <= previous || row.count <= 0 || row.count > total {
            return Err(invalid());
        }
        counts[qualifier.index()] = row.count.into();
        previous = row.qualifier;
    }
    Ok(counts)
}

pub(crate) fn encode_participation(value: &PlayerParticipation) -> wire::PlayerParticipation {
    use wire::player_participation::Kind;
    wire::PlayerParticipation {
        kind: Some(match value {
            PlayerParticipation::Playing => Kind::Playing(wire::Empty {}),
            PlayerParticipation::Lost { event, reason } => Kind::Lost(wire::LostParticipation {
                event: Some(core::EventSeq { value: event.0 }),
                reason: Some(encode_end_reason(*reason)),
            }),
            PlayerParticipation::Conceded { event } => {
                Kind::Conceded(core::EventSeq { value: event.0 })
            }
            PlayerParticipation::Left { event } => Kind::Left(core::EventSeq { value: event.0 }),
        }),
    }
}
pub(crate) fn decode_participation(
    value: wire::PlayerParticipation,
) -> Result<PlayerParticipation, WireError> {
    use wire::player_participation::Kind;
    match required(value.kind, "participation.kind")? {
        Kind::Playing(_) => Ok(PlayerParticipation::Playing),
        Kind::Lost(value) => Ok(PlayerParticipation::Lost {
            event: EventSeq(required(value.event, "participation.lost.event")?.value),
            reason: decode_end_reason(required(value.reason, "participation.lost.reason")?)?,
        }),
        Kind::Conceded(value) => Ok(PlayerParticipation::Conceded {
            event: EventSeq(value.value),
        }),
        Kind::Left(value) => Ok(PlayerParticipation::Left {
            event: EventSeq(value.value),
        }),
    }
}

pub(crate) fn encode_team(value: &TeamState) -> wire::TeamState {
    let TeamState {
        id,
        members,
        participation,
        starting_shared_life,
        shared_life,
        counters,
        designations,
    } = value;
    wire::TeamState {
        id: Some(encode_team_id(*id)),
        members: members.iter().copied().map(encode_player).collect(),
        starting_shared_life: starting_shared_life.map(vizier_core::CheckedI64::get),
        shared_life: shared_life.map(vizier_core::CheckedI64::get),
        counters: encode_counters(counters),
        designations: designations.iter().map(encode_designation).collect(),
        participation: Some(encode_team_participation(participation)),
    }
}
pub(crate) fn decode_team(value: wire::TeamState) -> Result<TeamState, WireError> {
    Ok(TeamState {
        id: decode_team_id(value.id, "team.id")?,
        members: value.members.into_iter().map(decode_player).collect(),
        participation: decode_team_participation(required(
            value.participation,
            "team.participation",
        )?)?,
        shared_life: value.shared_life.map(Into::into),
        starting_shared_life: value.starting_shared_life.map(Into::into),
        counters: decode_counters(value.counters)?,
        designations: value
            .designations
            .into_iter()
            .map(decode_designation)
            .collect::<Result<_, _>>()?,
    })
}

pub(crate) fn encode_team_participation(value: &TeamParticipation) -> wire::TeamParticipation {
    use wire::team_participation::Kind;
    wire::TeamParticipation {
        kind: Some(match value {
            TeamParticipation::Playing => Kind::Playing(wire::Empty {}),
            TeamParticipation::Lost { event, reason } => Kind::Lost(wire::TeamLost {
                event: Some(core::EventSeq { value: event.0 }),
                reason: Some(encode_end_reason(*reason)),
            }),
            TeamParticipation::Left { event } => Kind::Left(core::EventSeq { value: event.0 }),
        }),
    }
}

pub(crate) fn decode_team_participation(
    value: wire::TeamParticipation,
) -> Result<TeamParticipation, WireError> {
    use wire::team_participation::Kind;
    match required(value.kind, "team.participation.kind")? {
        Kind::Playing(_) => Ok(TeamParticipation::Playing),
        Kind::Lost(value) => Ok(TeamParticipation::Lost {
            event: EventSeq(required(value.event, "team.lost.event")?.value),
            reason: decode_end_reason(required(value.reason, "team.lost.reason")?)?,
        }),
        Kind::Left(value) => Ok(TeamParticipation::Left {
            event: EventSeq(value.value),
        }),
    }
}

pub(crate) fn encode_authority(value: &DecisionAuthority) -> wire::DecisionAuthority {
    use wire::decision_authority::Kind;
    wire::DecisionAuthority {
        kind: Some(match value {
            DecisionAuthority::SelfControlled => Kind::SelfControlled(wire::Empty {}),
            DecisionAuthority::ControlledBy { player, source } => {
                Kind::ControlledBy(wire::ControlledBy {
                    player: Some(encode_player(*player)),
                    source: Some(encode_reference(source)),
                })
            }
        }),
    }
}
pub(crate) fn decode_authority(
    value: wire::DecisionAuthority,
) -> Result<DecisionAuthority, WireError> {
    use wire::decision_authority::Kind;
    match required(value.kind, "authority.kind")? {
        Kind::SelfControlled(_) => Ok(DecisionAuthority::SelfControlled),
        Kind::ControlledBy(value) => Ok(DecisionAuthority::ControlledBy {
            player: decode_player(required(value.player, "authority.player")?),
            source: decode_reference(required(value.source, "authority.source")?)?,
        }),
    }
}
