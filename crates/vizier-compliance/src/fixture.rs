#[path = "fixture_commander.rs"]
mod commander;
use std::collections::{BTreeMap, VecDeque};

use vizier_core::{EventSeq, MatchId, ObjectId, PlayerId, ValidateDomain};
use vizier_magic::state::{
    CardLikeRepresentation, CounterKindId, DamageState, GameInt, ManaExpiry, ManaKind, ManaRiderId,
    ManaUnit, ObjectLocation, ObjectReference, ObjectRole, PermanentState, PhaseKind,
    PlayerTopology, PriorityState, RegionId, RegionScope, SeatId, StepKind, Timestamp,
    TopologyDescriptor, TurnGrant, TurnId, ZoneKind,
};
use vizier_magic::{CardPack, DefinitionId, MagicEngine};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;
#[path = "fixture_face.rs"]
pub(crate) mod face;

#[derive(Clone)]
pub struct BuiltFixture {
    pub engine: MagicEngine,
    pub players: BTreeMap<String, PlayerId>,
    pub objects: BTreeMap<String, ObjectId>,
}

#[path = "fixture_mana_restriction.rs"]
mod mana_restriction;
#[path = "fixture_timestamp.rs"]
mod timestamp;

/// Builds a validated production engine from a fully elaborated fixture.
///
/// Initial-state construction uses the trusted serialization domain types. It
/// does not add a test mutation path to the live engine. Once built, every
/// action crosses the normal command, reducer, event, and replay machinery.
///
/// # Errors
///
/// Returns a typed fixture error for unknown identities, unsupported state,
/// invalid domain invariants, or engine restore failures.
pub fn build_fixture(
    input: &proto::ComplianceInput,
    pack: CardPack,
) -> Result<BuiltFixture, ComplianceError> {
    let state = input
        .state
        .as_ref()
        .ok_or_else(|| ComplianceError::invalid("elaborated input has no state"))?;
    validate_supported_state(state)?;
    let first_actor = input
        .actions
        .iter()
        .find_map(|action| action.actor.as_deref())
        .ok_or_else(|| ComplianceError::invalid("case has no game action"))?;
    let players = player_ids(state, first_actor)?;
    let local_names = local_names(input);
    let definitions = resolve_objects(state, &pack, &local_names)?;
    let decks = build_decks(state, &players, &definitions)?;
    let outside_game = resolve_outside_game(state, &players, &pack, &local_names)?;
    let companion_pools = outside_game.clone();
    let header = input
        .header
        .as_ref()
        .ok_or_else(|| ComplianceError::invalid("elaborated input has no header"))?;
    let mut topology =
        TopologyDescriptor::standard_two_player([decks[0].0, decks[1].0], 20_i64.into());
    topology.players = decks
        .iter()
        .enumerate()
        .map(|(seat, (player, _))| {
            Ok(PlayerTopology {
                seat: SeatId(
                    u32::try_from(seat)
                        .map_err(|_| ComplianceError::invalid("too many fixture players"))?,
                ),
                player: *player,
                starting_life: 20_i64.into(),
            })
        })
        .collect::<Result<_, ComplianceError>>()?;
    if state.objects.iter().any(|object| {
        object
            .zone
            .as_ref()
            .is_some_and(|zone| zone.kind() == proto::ZoneKind::Ante)
    }) {
        topology.enabled_shared_zones.insert(ZoneKind::Ante);
    }
    let mut engine = MagicEngine::new_with_topology_and_outside_game(
        match_id(&header.case_id),
        rng_seed(header.seed.unwrap_or_default()),
        pack.clone(),
        &topology,
        decks.into_iter().collect(),
        outside_game,
        0,
    )
    .map_err(|error| ComplianceError::invalid(format!("build base fixture: {error}")))?;
    let object_ids = match_engine_objects(&engine, state, &players, &definitions)?;
    let mut record = engine.serialization_record();
    let mut state_record = record.state.serialization_record();
    apply_players(&mut state_record, state, &players)?;
    add_decks(&mut state_record, state, &players)?;
    apply_objects(
        &mut state_record,
        state,
        &players,
        &object_ids,
        &definitions,
        &pack,
    )?;
    commander::apply(&mut state_record, state, &players, &object_ids, &pack)?;
    commander::light_attractions(&mut state_record, state, &object_ids, &pack)?;
    apply_zone_order(&mut state_record, state, &players, &object_ids)?;
    apply_mana(
        &mut state_record,
        state,
        &players,
        &object_ids,
        pack.catalog(),
    )?;
    apply_turn_and_priority(&mut state_record, state, &players)?;
    timestamp::reserve_seeded_time(&mut state_record)?;
    let rebuilt = vizier_magic::MagicState::from_serialization_record(state_record);
    rebuilt
        .validate()
        .map_err(|error| ComplianceError::invalid(format!("validate fixture state: {error}")))?;
    record.initial_state = rebuilt.clone();
    record.state = rebuilt;
    record.idempotency.clear();
    record.batches.clear();
    record.in_flight = None;
    let mut selection = vizier_magic::CompanionSelection {
        choices: Vec::new(),
        minimum_deck_size: 0,
    };
    let mut companion_minimum = None;
    for descriptor in &state.players {
        let companion = match (&descriptor.companion, &descriptor.companion_definition) {
            (Some(_), Some(_)) => {
                return Err(ComplianceError::invalid(
                    "companion has both legacy and typed identities",
                ));
            }
            (Some(name), None) => Some(proto::DefinitionRef {
                kind: Some(proto::definition_ref::Kind::OracleName(name.clone())),
            }),
            (None, Some(definition)) => Some(definition.clone()),
            (None, None) => None,
        };
        if let Some(definition) = companion {
            let companion_id =
                crate::elaborate::resolve_definition(&pack, &local_names, &definition)?;
            if companion_minimum
                .replace(descriptor.companion_deck_minimum)
                .is_some_and(|minimum| minimum != descriptor.companion_deck_minimum)
            {
                return Err(ComplianceError::invalid(
                    "companion format minimum must agree for all players",
                ));
            }
            let slot = companion_pools
                .iter()
                .find(|(player, _)| *player == players[&descriptor.player])
                .and_then(|(_, cards)| cards.iter().position(|card| *card == companion_id))
                .ok_or_else(|| {
                    ComplianceError::invalid("chosen companion must be in the outside-game pool")
                })?;
            selection.choices.push((
                players[&descriptor.player],
                u32::try_from(slot)
                    .map_err(|_| ComplianceError::invalid("companion slot overflow"))?,
            ));
            selection.minimum_deck_size = usize::try_from(descriptor.companion_deck_minimum)
                .map_err(|_| ComplianceError::invalid("companion minimum overflow"))?;
        }
    }
    engine = if selection.choices.is_empty() {
        MagicEngine::from_serialization_record(pack, record)
            .map_err(|error| ComplianceError::invalid(format!("restore fixture engine: {error}")))?
    } else {
        MagicEngine::from_initial_companion_setup(pack, record, &selection).map_err(|error| {
            ComplianceError::invalid(format!("restore companion setup: {error}"))
        })?
    };
    Ok(BuiltFixture {
        engine,
        players,
        objects: object_ids,
    })
}

fn apply_zone_order(
    record: &mut vizier_magic::state::MagicStateRecord,
    source: &proto::StateDescriptor,
    players: &BTreeMap<String, PlayerId>,
    object_ids: &BTreeMap<String, ObjectId>,
) -> Result<(), ComplianceError> {
    for descriptor in &source.zones {
        let Some(zone) = descriptor.zone.as_ref() else {
            return Err(ComplianceError::invalid("zone descriptor has no zone"));
        };
        if descriptor.objects.is_empty() {
            continue;
        }
        let owner = zone
            .player
            .as_ref()
            .and_then(|label| players.get(label))
            .copied()
            .unwrap_or(PlayerId(1));
        let target = target_region(record, Some(zone), owner)?;
        let mut ordered = descriptor
            .objects
            .iter()
            .map(|alias| {
                object_ids.get(alias).copied().ok_or_else(|| {
                    ComplianceError::invalid(format!("zone contains unknown object ${alias}"))
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        if descriptor.order() == proto::ZoneOrder::TopToBottom {
            ordered.reverse();
        }
        let region = record
            .instances
            .get_mut(record.root_game)
            .and_then(|root| root.regions.get_mut(target))
            .ok_or_else(|| ComplianceError::fault("fixture target region disappeared"))?;
        if ordered
            .iter()
            .any(|object| !region.loose_objects.contains(object))
        {
            return Err(ComplianceError::invalid(
                "zone order lists an object outside that zone",
            ));
        }
        let ordered_set = ordered
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        region
            .loose_objects
            .retain(|object| !ordered_set.contains(object));
        region.loose_objects.splice(0..0, ordered);
    }
    Ok(())
}

fn validate_supported_state(state: &proto::StateDescriptor) -> Result<(), ComplianceError> {
    if !state.effects.is_empty()
        || !state.relations.is_empty()
        || !state.decisions.is_empty()
        || !state.extensions.is_empty()
        || state
            .knowledge
            .as_ref()
            .is_some_and(|value| !value.grants.is_empty() || !value.last_known.is_empty())
    {
        return Err(ComplianceError::unsupported(
            "the initial adapter slice cannot construct effects, relations, decisions, or knowledge grants",
        ));
    }
    if let Some(turn) = state.turn.as_ref() {
        if !turn.skipped.is_empty() {
            return Err(ComplianceError::unsupported(
                "the fixture adapter cannot construct skipped turn steps",
            ));
        }
        if !matches!(
            (turn.phase(), turn.step()),
            (
                proto::Phase::Beginning,
                proto::Step::Untap | proto::Step::Upkeep | proto::Step::Draw
            ) | (
                proto::Phase::PrecombatMain | proto::Phase::PostcombatMain,
                proto::Step::None
            ) | (
                proto::Phase::Ending,
                proto::Step::End | proto::Step::Cleanup
            )
        ) {
            return Err(ComplianceError::unsupported(
                "the fixture adapter requires a stable noncombat priority boundary",
            ));
        }
    }
    Ok(())
}

fn player_ids(
    state: &proto::StateDescriptor,
    first_actor: &str,
) -> Result<BTreeMap<String, PlayerId>, ComplianceError> {
    let labels = state.topology.as_ref().map_or_else(
        || {
            state
                .players
                .iter()
                .map(|player| player.player.clone())
                .collect()
        },
        |topology| topology.players.clone(),
    );
    if labels.len() < 2
        || !labels.iter().any(|label| label == first_actor)
        || labels
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != labels.len()
    {
        return Err(ComplianceError::unsupported(
            "fixture requires at least two distinct players including the first actor",
        ));
    }
    if labels.len() > 2 {
        // Multiplayer turn order follows the declared/inferred label order,
        // independent of which player performs the fixture's first action.
        return labels
            .into_iter()
            .enumerate()
            .map(|(index, label)| {
                let id = u32::try_from(index)
                    .ok()
                    .and_then(|id| id.checked_add(1))
                    .ok_or_else(|| ComplianceError::invalid("too many fixture players"))?;
                Ok((label, PlayerId(id)))
            })
            .collect();
    }
    let other = labels
        .iter()
        .find(|label| label.as_str() != first_actor)
        .expect("two distinct labels");
    Ok(BTreeMap::from([
        (first_actor.to_owned(), PlayerId(1)),
        (other.clone(), PlayerId(2)),
    ]))
}

fn resolve_objects(
    state: &proto::StateDescriptor,
    pack: &CardPack,
    local_names: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, DefinitionId>, ComplianceError> {
    state
        .objects
        .iter()
        .map(|object| {
            let definition = object.definition.as_ref().ok_or_else(|| {
                ComplianceError::invalid(format!("object ${} has no definition", object.alias))
            })?;
            if let Some(proto::definition_ref::Kind::OracleId(id)) = definition.kind.as_ref() {
                crate::oracle_identity::validate(id)?;
                let resolved = pack.id_for_oracle(id).ok_or_else(|| {
                    ComplianceError::unsupported(format!(
                        "Oracle card {id} is unavailable in this adapter"
                    ))
                })?;
                return Ok((object.alias.clone(), resolved));
            }
            let name = match definition.kind.as_ref() {
                Some(proto::definition_ref::Kind::OracleId(_)) => unreachable!(),
                Some(proto::definition_ref::Kind::OracleName(name)) => name,
                Some(proto::definition_ref::Kind::LocalAlias(alias)) => {
                    local_names.get(alias).ok_or_else(|| {
                        ComplianceError::invalid(format!("unknown local definition @{alias}"))
                    })?
                }
                Some(proto::definition_ref::Kind::PortableKey(key)) => {
                    return Err(ComplianceError::unsupported(format!(
                        "portable definition {key} is unavailable"
                    )));
                }
                None => {
                    return Err(ComplianceError::invalid(format!(
                        "object ${} has an empty definition",
                        object.alias
                    )));
                }
            };
            let id = pack.id_for_name(name).ok_or_else(|| {
                ComplianceError::invalid(format!("unknown canonical card name {name:?}"))
            })?;
            Ok((object.alias.clone(), id))
        })
        .collect()
}

fn build_decks(
    state: &proto::StateDescriptor,
    players: &BTreeMap<String, PlayerId>,
    definitions: &BTreeMap<String, DefinitionId>,
) -> Result<Vec<(PlayerId, Vec<DefinitionId>)>, ComplianceError> {
    let mut decks = BTreeMap::<PlayerId, Vec<DefinitionId>>::new();
    for player in players.values() {
        decks.insert(*player, Vec::new());
    }
    for object in &state.objects {
        let player = players
            .get(&object.owner)
            .ok_or_else(|| ComplianceError::invalid(format!("unknown owner {}", object.owner)))?;
        decks
            .get_mut(player)
            .expect("known player")
            .push(definitions[&object.alias]);
    }
    Ok(decks.into_iter().collect())
}

fn resolve_outside_game(
    state: &proto::StateDescriptor,
    players: &BTreeMap<String, PlayerId>,
    pack: &CardPack,
    local_names: &BTreeMap<String, String>,
) -> Result<Vec<(PlayerId, Vec<DefinitionId>)>, ComplianceError> {
    state
        .players
        .iter()
        .map(|player| {
            let id = players.get(&player.player).copied().ok_or_else(|| {
                ComplianceError::invalid(format!("unknown player {}", player.player))
            })?;
            if !player.outside_game.is_empty() && !player.outside_game_definitions.is_empty() {
                return Err(ComplianceError::invalid(
                    "outside-game pool has both legacy and typed identities",
                ));
            }
            let mut definitions = Vec::new();
            for name in &player.outside_game {
                definitions.push(crate::elaborate::resolve_definition(
                    pack,
                    local_names,
                    &proto::DefinitionRef {
                        kind: Some(proto::definition_ref::Kind::OracleName(name.clone())),
                    },
                )?);
            }
            for definition in &player.outside_game_definitions {
                definitions.push(crate::elaborate::resolve_definition(
                    pack,
                    local_names,
                    definition,
                )?);
            }
            Ok((id, definitions))
        })
        .collect()
}

fn match_engine_objects(
    engine: &MagicEngine,
    state: &proto::StateDescriptor,
    players: &BTreeMap<String, PlayerId>,
    definitions: &BTreeMap<String, DefinitionId>,
) -> Result<BTreeMap<String, ObjectId>, ComplianceError> {
    let mut candidates = BTreeMap::<(PlayerId, DefinitionId), VecDeque<ObjectId>>::new();
    for (id, object) in engine.state().objects().iter() {
        let Some(definition) = object_definition(object) else {
            continue;
        };
        let Some(owner) = owner_from_library(engine, object.location.region) else {
            continue;
        };
        candidates
            .entry((owner, definition))
            .or_default()
            .push_back(id);
    }
    let mut output = BTreeMap::new();
    for object in &state.objects {
        let owner = players[&object.owner];
        let definition = definitions[&object.alias];
        let id = candidates
            .get_mut(&(owner, definition))
            .and_then(VecDeque::pop_front)
            .ok_or_else(|| {
                ComplianceError::fault(format!("base setup omitted object ${}", object.alias))
            })?;
        output.insert(object.alias.clone(), id);
    }
    Ok(output)
}

fn owner_from_library(engine: &MagicEngine, region: RegionId) -> Option<PlayerId> {
    let region = engine.state().root_instance().regions.get(region)?;
    match region.scope {
        RegionScope::Player(player) if region.kind == ZoneKind::Library => Some(player),
        _ => None,
    }
}

fn apply_players(
    record: &mut vizier_magic::state::MagicStateRecord,
    source: &proto::StateDescriptor,
    players: &BTreeMap<String, PlayerId>,
) -> Result<(), ComplianceError> {
    let root = record
        .instances
        .get_mut(record.root_game)
        .ok_or_else(|| ComplianceError::fault("base fixture has no root game"))?;
    for descriptor in &source.players {
        let id = players.get(&descriptor.player).ok_or_else(|| {
            ComplianceError::invalid(format!("unknown player {}", descriptor.player))
        })?;
        let player = root
            .players
            .get_mut(id)
            .ok_or_else(|| ComplianceError::fault("base fixture omitted a player"))?;
        player.life = GameInt::new(descriptor.life);
        for counter in &descriptor.counters {
            player
                .counters
                .insert(counter_kind(&counter.kind)?, GameInt::new(counter.amount));
        }
        let turn_number = source.turn.as_ref().map_or(1, |turn| turn.number);
        player.turn_usage.turn = TurnId(turn_number);
        if let Some(usage) = descriptor.turn_usage.as_ref() {
            player.turn_usage.lands_played = GameInt::new(usage.lands_played);
            player.turn_usage.cards_drawn = GameInt::new(usage.cards_drawn);
            player.turn_usage.spells_cast = GameInt::new(usage.spells_cast);
            player.turn_usage.attacks_declared = GameInt::new(usage.attacks_declared);
        }
    }
    Ok(())
}

fn apply_turn_and_priority(
    record: &mut vizier_magic::state::MagicStateRecord,
    source: &proto::StateDescriptor,
    players: &BTreeMap<String, PlayerId>,
) -> Result<(), ComplianceError> {
    let descriptor = source
        .turn
        .as_ref()
        .ok_or_else(|| ComplianceError::invalid("elaborated state has no turn"))?;
    if descriptor.number == 0 {
        return Err(ComplianceError::invalid("turn number must be positive"));
    }
    let active_player = players
        .get(&descriptor.active_player)
        .copied()
        .ok_or_else(|| ComplianceError::invalid("turn has an unknown active player"))?;
    let upcoming_turns = descriptor
        .upcoming_players
        .iter()
        .map(|label| {
            Ok(TurnGrant {
                player: players
                    .get(label)
                    .copied()
                    .ok_or_else(|| ComplianceError::invalid("turn queue has an unknown player"))?,
                source: None,
                created_at: Timestamp(1),
            })
        })
        .collect::<Result<VecDeque<_>, ComplianceError>>()?;
    let revision = record.revision;
    let root = record
        .instances
        .get_mut(record.root_game)
        .ok_or_else(|| ComplianceError::fault("base fixture has no root game"))?;
    let (_, flow) = root
        .flows
        .iter_mut()
        .next()
        .ok_or_else(|| ComplianceError::fault("base fixture has no root flow"))?;
    flow.turn.turn = TurnId(descriptor.number);
    flow.turn.ordinal = descriptor.number;
    flow.turn.player = vizier_magic::state::TurnPlayer::Active(active_player);
    flow.turn.normal_turn_player = active_player;
    // Authored fixtures describe a settled game, including when their first
    // actor is responding during another player's turn.
    flow.turn.player_turn_starts = players
        .values()
        .map(|player| {
            let started = if *player == active_player {
                flow.turn.started_at
            } else {
                Timestamp(0)
            };
            (*player, started)
        })
        .collect::<std::collections::BTreeMap<_, _>>()
        .into();
    flow.turn.phase = map_phase(descriptor.phase())?;
    flow.turn.step = map_step(descriptor.step())?;
    flow.turn.cleanup_iteration = descriptor.cleanup_iteration;
    flow.turn.schedule = (!upcoming_turns.is_empty()).then(|| {
        Box::new(vizier_magic::state::TurnScheduleExtras {
            upcoming_turns,
            ..Default::default()
        })
    });

    let priority = source
        .priority
        .as_ref()
        .ok_or_else(|| ComplianceError::invalid("elaborated state has no priority"))?;
    flow.priority = if priority.available {
        PriorityState::Window {
            holder: priority_player(priority.holder.as_deref(), players, "holder")?,
            started_with: priority_player(
                priority.started_with.as_deref(),
                players,
                "starting player",
            )?,
            passed: priority
                .passed
                .iter()
                .map(|label| {
                    players
                        .get(label)
                        .copied()
                        .ok_or_else(|| ComplianceError::invalid("priority has an unknown passer"))
                })
                .collect::<Result<Vec<_>, _>>()?,
            revision,
        }
    } else {
        PriorityState::Unavailable
    };
    if descriptor.number == 1
        && descriptor.phase() == proto::Phase::Beginning
        && descriptor.step() == proto::Step::Untap
        && !priority.available
    {
        for player in root.players.values_mut() {
            player.opening_hand.status = vizier_magic::state::OpeningHandStatus::Deciding;
            player.opening_hand.starting_size = u32::try_from(
                source
                    .objects
                    .iter()
                    .filter(|object| {
                        object.zone.as_ref().is_some_and(|zone| {
                            zone.kind() == proto::ZoneKind::Hand
                                && zone.player.as_ref().and_then(|label| players.get(label))
                                    == Some(&player.id)
                        })
                    })
                    .count(),
            )
            .map_err(|_| ComplianceError::invalid("opening hand too large"))?;
        }
    }
    Ok(())
}

fn priority_player(
    label: Option<&str>,
    players: &BTreeMap<String, PlayerId>,
    field: &str,
) -> Result<PlayerId, ComplianceError> {
    label
        .and_then(|label| players.get(label).copied())
        .ok_or_else(|| ComplianceError::invalid(format!("priority has an unknown {field}")))
}

fn map_phase(value: proto::Phase) -> Result<PhaseKind, ComplianceError> {
    match value {
        proto::Phase::Beginning => Ok(PhaseKind::Beginning),
        proto::Phase::PrecombatMain => Ok(PhaseKind::PrecombatMain),
        proto::Phase::Combat => Ok(PhaseKind::Combat),
        proto::Phase::PostcombatMain => Ok(PhaseKind::PostcombatMain),
        proto::Phase::Ending => Ok(PhaseKind::Ending),
        proto::Phase::Unspecified => Err(ComplianceError::invalid("turn phase is unspecified")),
    }
}

fn map_step(value: proto::Step) -> Result<Option<StepKind>, ComplianceError> {
    match value {
        proto::Step::None => Ok(None),
        proto::Step::Untap => Ok(Some(StepKind::Untap)),
        proto::Step::Upkeep => Ok(Some(StepKind::Upkeep)),
        proto::Step::Draw => Ok(Some(StepKind::Draw)),
        proto::Step::BeginningOfCombat => Ok(Some(StepKind::BeginningOfCombat)),
        proto::Step::DeclareAttackers => Ok(Some(StepKind::DeclareAttackers)),
        proto::Step::DeclareBlockers => Ok(Some(StepKind::DeclareBlockers)),
        proto::Step::FirstStrikeCombatDamage => Ok(Some(StepKind::FirstStrikeCombatDamage)),
        proto::Step::CombatDamage => Ok(Some(StepKind::CombatDamage)),
        proto::Step::EndOfCombat => Ok(Some(StepKind::EndOfCombat)),
        proto::Step::End => Ok(Some(StepKind::End)),
        proto::Step::Cleanup => Ok(Some(StepKind::Cleanup)),
        proto::Step::Unspecified => Err(ComplianceError::invalid("turn step is unspecified")),
    }
}

fn apply_objects(
    record: &mut vizier_magic::state::MagicStateRecord,
    source: &proto::StateDescriptor,
    players: &BTreeMap<String, PlayerId>,
    object_ids: &BTreeMap<String, ObjectId>,
    definitions: &BTreeMap<String, DefinitionId>,
    pack: &CardPack,
) -> Result<(), ComplianceError> {
    for descriptor in &source.objects {
        let id = object_ids[&descriptor.alias];
        let owner = players[&descriptor.owner];
        let target = target_region(record, descriptor.zone.as_ref(), owner)?;
        move_object(record, id, target)?;
        let object = record
            .objects_mut()
            .get_mut(id)
            .ok_or_else(|| ComplianceError::fault("fixture object disappeared"))?;
        if object_definition(object) != Some(definitions[&descriptor.alias]) {
            return Err(ComplianceError::fault(
                "fixture definition changed during setup",
            ));
        }
        let object = record
            .objects_mut()
            .get_mut(id)
            .ok_or_else(|| ComplianceError::fault("fixture object disappeared"))?;
        face::apply(object, descriptor.face.as_ref(), pack)?;
        commander::hide_agenda(object, &descriptor.agenda, pack)?;
        object.entered_location_at = Timestamp(1);
        object.role = role(descriptor, players)?;
        for counter in &descriptor.counters {
            object
                .counters
                .insert(counter_kind(&counter.kind)?, GameInt::new(counter.amount));
        }
        if matches!(object.role, ObjectRole::Permanent(_)) {
            let definition = definitions[&descriptor.alias];
            if let Some(loyalty) = pack
                .default_face(definition)
                .and_then(|face| face.loyalty.as_ref())
            {
                let vizier_content_magic::NumberExpr::Constant(value) = loyalty else {
                    return Err(ComplianceError::unsupported(
                        "fixture cannot initialize variable loyalty",
                    ));
                };
                object
                    .counters
                    .entry(CounterKindId(u32::from(
                        vizier_content_magic::CounterKind::Loyalty.tag(),
                    )))
                    .or_insert(GameInt::new(*value));
            }
        }
        object.keyword_counter_stamps = vizier_magic::state::keyword_counter_stamps::initial(
            &object.counters,
            object.entered_location_at,
        );
    }
    Ok(())
}

pub(crate) fn counter_kind(name: &str) -> Result<CounterKindId, ComplianceError> {
    let kind = vizier_content_magic::CounterKind::ALL
        .iter()
        .find(|kind| kind.source_name() == name)
        .ok_or_else(|| ComplianceError::invalid(format!("unknown counter kind {name}")))?;
    Ok(vizier_magic::counter_kind_id(*kind))
}

fn target_region(
    record: &vizier_magic::state::MagicStateRecord,
    zone: Option<&proto::ZoneRef>,
    owner: PlayerId,
) -> Result<RegionId, ComplianceError> {
    let zone = zone.ok_or_else(|| ComplianceError::invalid("object has no zone"))?;
    let kind = map_zone(zone.kind())?;
    let root = record
        .instances
        .get(record.root_game)
        .ok_or_else(|| ComplianceError::fault("base fixture has no root game"))?;
    if is_deck_zone(zone.kind()) {
        return root
            .variant_deck(owner)
            .ok_or_else(|| ComplianceError::fault("fixture omitted a command zone deck"));
    }
    root.regions
        .iter()
        .find_map(|(id, region)| {
            if region.kind != kind || is_deck_region(region) {
                return None;
            }
            match region.scope {
                RegionScope::Player(player) => (player == owner).then_some(id),
                RegionScope::Shared | RegionScope::Flow(_) => Some(id),
                RegionScope::Team(_) => None,
            }
        })
        .ok_or_else(|| {
            ComplianceError::unsupported(format!("engine has no region for {:?}", zone.kind()))
        })
}

/// A part of the command zone that one player owns is a deck, which the
/// zone name `command` does not mean.
fn is_deck_region(region: &vizier_magic::state::RegionState) -> bool {
    region.kind == ZoneKind::Command && matches!(region.scope, RegionScope::Player(_))
}

/// A player has one deck in the command zone, a scheme deck or a planar deck.
const fn is_deck_zone(kind: proto::ZoneKind) -> bool {
    matches!(
        kind,
        proto::ZoneKind::SchemeDeck | proto::ZoneKind::PlanarDeck | proto::ZoneKind::AttractionDeck
    )
}

/// Gives each player who states such a deck the region that holds it.
fn add_decks(
    record: &mut vizier_magic::state::MagicStateRecord,
    source: &proto::StateDescriptor,
    players: &BTreeMap<String, PlayerId>,
) -> Result<(), ComplianceError> {
    // A deck without a card is stated by its zone alone.
    let zones = source
        .objects
        .iter()
        .filter_map(|object| object.zone.as_ref())
        .chain(
            source
                .zones
                .iter()
                .filter_map(|descriptor| descriptor.zone.as_ref()),
        )
        .filter(|zone| is_deck_zone(zone.kind()));
    for zone in zones {
        let owner = zone
            .player
            .as_ref()
            .and_then(|label| players.get(label))
            .copied()
            .ok_or_else(|| ComplianceError::invalid("a command zone deck names its player"))?;
        record
            .instances
            .get_mut(record.root_game)
            .ok_or_else(|| ComplianceError::fault("base fixture has no root game"))?
            .add_variant_deck(owner)
            .map_err(|_| ComplianceError::fault("fixture cannot add a command zone deck"))?;
    }
    Ok(())
}

fn move_object(
    record: &mut vizier_magic::state::MagicStateRecord,
    object: ObjectId,
    target: RegionId,
) -> Result<(), ComplianceError> {
    let current = record
        .objects()
        .get(object)
        .ok_or_else(|| ComplianceError::fault("fixture object disappeared"))?
        .location
        .region;
    let root = record
        .instances
        .get_mut(record.root_game)
        .ok_or_else(|| ComplianceError::fault("base fixture has no root game"))?;
    let source = root
        .regions
        .get_mut(current)
        .ok_or_else(|| ComplianceError::fault("fixture source region disappeared"))?;
    source
        .loose_objects
        .retain(|candidate| *candidate != object);
    let destination = root
        .regions
        .get_mut(target)
        .ok_or_else(|| ComplianceError::fault("fixture target region disappeared"))?;
    destination.loose_objects.push(object);
    record
        .objects_mut()
        .get_mut(object)
        .expect("checked object")
        .location = ObjectLocation {
        region: target,
        container: None,
    };
    Ok(())
}

fn role(
    object: &proto::ObjectDescriptor,
    players: &BTreeMap<String, PlayerId>,
) -> Result<ObjectRole, ComplianceError> {
    match object.role() {
        proto::ObjectRole::ZoneCard => Ok(ObjectRole::ZoneCard),
        proto::ObjectRole::Permanent => {
            let controller = players.get(&object.controller).ok_or_else(|| {
                ComplianceError::invalid(format!("unknown controller {}", object.controller))
            })?;
            Ok(ObjectRole::Permanent(PermanentState {
                base_controller: *controller,
                controlled_since: Timestamp(if object.controlled_since < 0 {
                    0
                } else {
                    u64::try_from(object.controlled_since).unwrap_or(0)
                }),
                tapped: object.tapped,
                tap_state_epoch: Timestamp(1),
                phased_out: object.phased_out,
                damage: DamageState {
                    marked: GameInt::new(object.damage),
                    deathtouch_sources: Vec::new(),
                    last_marked_at: None,
                },
                // The seeded turn starts at time 1. A permanent controlled
                // since before that turn also entered before it.
                battlefield_timestamp: Timestamp(u64::from(object.controlled_since >= 0)),
                last_declared_attacker_turn: None,
            }))
        }
        proto::ObjectRole::Spell | proto::ObjectRole::StackAbility | proto::ObjectRole::Emblem => {
            Err(ComplianceError::unsupported(
                "initial spell, ability, and emblem roles are not in the first adapter slice",
            ))
        }
        proto::ObjectRole::Unspecified => {
            Err(ComplianceError::invalid("object role is unspecified"))
        }
    }
}

fn apply_mana(
    record: &mut vizier_magic::state::MagicStateRecord,
    source: &proto::StateDescriptor,
    players: &BTreeMap<String, PlayerId>,
    objects: &BTreeMap<String, ObjectId>,
    catalog: &vizier_content_magic::DefinitionCatalog,
) -> Result<(), ComplianceError> {
    let root = record
        .instances
        .get_mut(record.root_game)
        .ok_or_else(|| ComplianceError::fault("base fixture has no root game"))?;
    for pool in &source.mana_pools {
        let player_id = players.get(&pool.player).ok_or_else(|| {
            ComplianceError::invalid(format!("unknown mana player {}", pool.player))
        })?;
        let player = root
            .players
            .get_mut(player_id)
            .ok_or_else(|| ComplianceError::fault("base fixture omitted a player"))?;
        player.mana = pool
            .units
            .iter()
            .map(|unit| {
                let alias = unit
                    .source
                    .as_deref()
                    .ok_or_else(|| ComplianceError::invalid("mana unit requires a source"))?;
                let source = objects.get(alias).ok_or_else(|| {
                    ComplianceError::invalid(format!("unknown mana source ${alias}"))
                })?;
                // One name can stand for several terms.
                let mut restrictions = Vec::new();
                for key in &unit.restrictions {
                    restrictions.extend(mana_restriction::parse(&catalog.registries, key)?);
                }
                restrictions.sort_unstable();
                restrictions.dedup();
                let mut riders = unit
                    .riders
                    .iter()
                    .map(|key| mana_rider(key))
                    .collect::<Result<Vec<_>, _>>()?;
                riders.sort_unstable();
                riders.dedup();
                Ok(ManaUnit {
                    kind: map_mana(unit.kind())?,
                    amount: GameInt::new(unit.amount),
                    source: ObjectReference::Live(*source),
                    produced_by: EventSeq(0),
                    restrictions,
                    riders,
                    snow: unit.snow,
                    cast_only: None,
                    expires: map_expiry(unit.expires()),
                })
            })
            .collect::<Result<Vec<_>, ComplianceError>>()?;
    }
    Ok(())
}

fn mana_rider(key: &str) -> Result<ManaRiderId, ComplianceError> {
    match key {
        "uncounterable_if_spent" => Ok(ManaRiderId(1)),
        _ => Err(ComplianceError::invalid(format!(
            "unknown mana spend rider {key}"
        ))),
    }
}

fn object_definition(object: &vizier_magic::state::ObjectState) -> Option<DefinitionId> {
    object
        .representation
        .card_like()
        .and_then(CardLikeRepresentation::card_definition)
}

fn local_names(input: &proto::ComplianceInput) -> BTreeMap<String, String> {
    input
        .definitions
        .iter()
        .filter_map(|definition| match &definition.kind {
            Some(proto::local_definition::Kind::Card(card)) => {
                Some((definition.alias.clone(), card.name.clone()))
            }
            _ => None,
        })
        .collect()
}

fn match_id(case_id: &str) -> MatchId {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(case_id.as_bytes());
    MatchId(digest[..16].try_into().expect("sixteen bytes"))
}

fn rng_seed(seed: u64) -> [u8; 32] {
    let mut output = [0_u8; 32];
    for chunk in output.as_chunks_mut::<8>().0 {
        chunk.copy_from_slice(&seed.to_le_bytes());
    }
    output
}

fn map_zone(value: proto::ZoneKind) -> Result<ZoneKind, ComplianceError> {
    match value {
        proto::ZoneKind::Library => Ok(ZoneKind::Library),
        proto::ZoneKind::Hand => Ok(ZoneKind::Hand),
        proto::ZoneKind::Battlefield => Ok(ZoneKind::Battlefield),
        proto::ZoneKind::Graveyard => Ok(ZoneKind::Graveyard),
        proto::ZoneKind::Stack => Ok(ZoneKind::Stack),
        proto::ZoneKind::Exile => Ok(ZoneKind::Exile),
        proto::ZoneKind::Command
        | proto::ZoneKind::SchemeDeck
        | proto::ZoneKind::PlanarDeck
        | proto::ZoneKind::AttractionDeck => Ok(ZoneKind::Command),
        proto::ZoneKind::Ante => Ok(ZoneKind::Ante),
        proto::ZoneKind::Extension | proto::ZoneKind::Unspecified => Err(
            ComplianceError::unsupported("extension or unspecified zone"),
        ),
    }
}

fn map_mana(value: proto::ManaKind) -> Result<ManaKind, ComplianceError> {
    match value {
        proto::ManaKind::White => Ok(ManaKind::White),
        proto::ManaKind::Blue => Ok(ManaKind::Blue),
        proto::ManaKind::Black => Ok(ManaKind::Black),
        proto::ManaKind::Red => Ok(ManaKind::Red),
        proto::ManaKind::Green => Ok(ManaKind::Green),
        proto::ManaKind::Colorless | proto::ManaKind::Generic => Ok(ManaKind::Colorless),
        proto::ManaKind::Snow | proto::ManaKind::Variable | proto::ManaKind::Unspecified => Err(
            ComplianceError::unsupported("snow, variable, or unspecified mana pool kind"),
        ),
    }
}

const fn map_expiry(value: proto::ManaExpiry) -> ManaExpiry {
    match value {
        proto::ManaExpiry::Step | proto::ManaExpiry::Unspecified => ManaExpiry::Step,
        proto::ManaExpiry::Phase => ManaExpiry::Phase,
        proto::ManaExpiry::Turn => ManaExpiry::Turn,
        proto::ManaExpiry::Never => ManaExpiry::Never,
    }
}

#[cfg(test)]
mod tests {
    use vizier_core::ValidateDomain;
    use vizier_magic::state::{RegionOrder, RegionScope, ZoneKind};

    use super::build_fixture;
    use crate::{compile_fixture_pack, elaborate_input, parse_input};

    const BEAR: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/03-combat/bear-damages-player.mtg"
    ));
    const DRAW_STEP: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/07-turn/draw-step-active-player-draws-additional-card.mtg"
    ));
    const ORDERED_GRAVEYARD: &str = r#"
compliance = 3;
id = "foundation.zones.ordered_graveyard_fixture";
case = "An authored graveyard preserves bottom-to-top order";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;

definitions {
  card @lower { name = "Fixture Lower Creature"; types = [creature]; power = 1; toughness = 1; }
  card @upper { name = "Fixture Upper Creature"; types = [creature]; power = 1; toughness = 1; }
}

state {
  zone A.graveyard bottom_to_top {
    card @lower as $lower;
    card @upper as $upper;
  }
}

actions { A pass priority; }
"#;

    #[test]
    fn elaborated_bear_builds_a_valid_production_state() {
        let parsed = parse_input(BEAR, "bear.mtg").expect("parse");
        let pack = compile_fixture_pack(&parsed).expect("pack");
        let input = elaborate_input(parsed, &pack).expect("elaborate");
        let fixture = build_fixture(&input, pack).expect("fixture");

        fixture.engine.state().validate().expect("valid state");
        assert!(fixture.objects.contains_key("bear"));
    }

    #[test]
    fn authored_upkeep_boundary_builds_a_valid_production_state() {
        let parsed = parse_input(DRAW_STEP, "draw-step.mtg").expect("parse");
        let pack = compile_fixture_pack(&parsed).expect("pack");
        let input = elaborate_input(parsed, &pack).expect("elaborate");
        for active in ["A", "B"] {
            let mut input = input.clone();
            input
                .state
                .as_mut()
                .expect("state")
                .turn
                .as_mut()
                .expect("turn")
                .active_player = active.into();
            let fixture = build_fixture(&input, pack.clone()).expect("fixture");
            let view = fixture.engine.project(fixture.players["A"]);

            fixture.engine.state().validate().expect("valid state");
            assert_eq!(view.turn.phase, vizier_magic::state::PhaseKind::Beginning);
            assert_eq!(view.turn.step, Some(vizier_magic::state::StepKind::Upkeep));
            assert_eq!(view.turn.active_player, Some(fixture.players[active]));
            let root = fixture.engine.state().root_instance();
            let turn = &root.flows.iter().next().expect("flow").1.turn;
            assert_eq!(
                turn.player_turn_starts[&fixture.players[active]],
                turn.started_at
            );
            let other = if active == "A" { "B" } else { "A" };
            assert_eq!(
                turn.player_turn_starts[&fixture.players[other]],
                vizier_magic::state::Timestamp(0)
            );
        }
    }

    #[test]
    fn authored_graveyard_order_reaches_the_production_region() {
        let parsed = parse_input(ORDERED_GRAVEYARD, "ordered-graveyard.mtg").expect("parse");
        let pack = compile_fixture_pack(&parsed).expect("pack");
        let input = elaborate_input(parsed, &pack).expect("elaborate");
        let fixture = build_fixture(&input, pack).expect("fixture");
        let root = fixture.engine.state().root_instance();
        let graveyard = root
            .regions
            .values()
            .iter()
            .find(|region| {
                region.kind == ZoneKind::Graveyard
                    && region.scope == RegionScope::Player(fixture.players["A"])
            })
            .expect("A graveyard");

        assert_eq!(graveyard.order, RegionOrder::TopAtEnd);
        assert_eq!(
            graveyard.loose_objects,
            [fixture.objects["lower"], fixture.objects["upper"]]
        );
    }
}
