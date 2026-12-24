use super::*;
use crate::state::{
    AffectedSetPolicy, ContinuousEffect, ContinuousLayer, DamageState, EffectKind, EffectState,
    LayerPart, PermanentState, RegionPlacement, RelationEndpoint, RelationKind, RelationState,
    TypedValue, ZoneChangeRequest,
};

const RELIC: &str = "00000000-0000-4000-8000-000000000989";
const AURA: &str = "0dd090b2-c801-4b5b-8f6d-5b4ae7d3b366";
const END_CLOCK: &str = "00000000-0000-4000-8000-000000000988";
const TURN_VESSEL: &str = "00000000-0000-4000-8000-000000000987";
const SIRENS_CALL: &str = "269fc857-a052-4f0a-9759-467ccf42bebb";
const POINTER: &str = "00000000-0000-4000-8000-000000000982";
const OUBLIETTE: &str = "c753e9e3-9374-4e3c-8622-94576a8c1da3";
const PARALYZE: &str = "e9b4e857-39e5-4a06-89ad-3dd94b3f252a";
const POWER_LEAK: &str = "dc2f0000-870b-487f-9623-618fc8eb9765";
const BRONZE_TABLET: &str = "a1ab033f-9605-4ca2-a98b-c0b2e1599609";
const CYCLONE: &str = "fc9e82b2-f148-431b-9312-97b7101cffe4";
const DEMONIC_HORDES: &str = "2847c8a0-f6aa-4e4a-a7b8-fc116436a264";
const SHAPESHIFTER: &str = "82a6d89d-9215-4540-b7d5-26cdd6afb05b";
const SOURCES: &str = concat!(
    include_str!("../../../../fixtures/cards/counter-payment-quantity.jsonl"),
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000982","name":"Departure Pointer","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{3}, {T}: This artifact deals 1 damage to any target."}"#,
    "\n",
    r#"{"oracle_id":"269fc857-a052-4f0a-9759-467ccf42bebb","name":"Siren's Call","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Cast this spell only during an opponent's turn, before attackers are declared.\nCreatures the active player controls attack this turn if able.\nAt the beginning of the next end step, destroy all non-Wall creatures that player controls that didn't attack this turn. Ignore this effect for each creature the player didn't control continuously since the beginning of the turn."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000987","name":"Departure Turn Vessel","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"This artifact enters tapped.\nThis artifact doesn't untap during your untap step.\nIf you would begin your turn while this artifact is tapped, you may skip that turn instead. If you do, untap this artifact.\n{T}: Take an extra turn after this one."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000989","name":"Departure Relic","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: Draw a card."}"#,
    "\n",
    r#"{"oracle_id":"0dd090b2-c801-4b5b-8f6d-5b4ae7d3b366","name":"Borrowed Control","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nYou control enchanted creature."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000988","name":"Departure Clock","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"At the beginning of each end step, put a +1/+1 counter on this creature for each creature that died this turn.","power":"1","toughness":"1"}"#,
);

fn engine() -> MagicEngine {
    engine_with_players(&[PlayerId(1), PlayerId(2), PlayerId(3)])
}

fn engine_with_players(players: &[PlayerId]) -> MagicEngine {
    engine_with_hand(
        players,
        &[BEARS, RELIC, AURA, "fc04f621-338b-4d4c-bf57-5e5a00d990f0"],
    )
}

fn engine_with_hand(players: &[PlayerId], hand: &[&str]) -> MagicEngine {
    let payment_cards = include_str!("../../../../fixtures/cards/sets/ARN/candidates.jsonl")
        .lines()
        .chain(include_str!("../../../../fixtures/cards/sets/ATQ/candidates.jsonl").lines())
        .chain(include_str!("../../../../fixtures/cards/unlimited-playtest.jsonl").lines())
        .filter(|line| {
            [
                OUBLIETTE,
                PARALYZE,
                POWER_LEAK,
                BRONZE_TABLET,
                CYCLONE,
                DEMONIC_HORDES,
                SHAPESHIFTER,
            ]
            .iter()
            .any(|id| line.contains(id))
        })
        .collect::<Vec<_>>()
        .join("\n");
    let pack = CardPack::subgame_fixture(&format!(
        "{CARDS}\n{SOURCES}\n{payment_cards}\n{}",
        include_str!("../../../../fixtures/cards/subgame.jsonl")
    ))
    .unwrap();
    engine_with_hand_from_pack(pack, players, hand)
}

fn engine_with_hand_from_pack(pack: CardPack, players: &[PlayerId], hand: &[&str]) -> MagicEngine {
    let mut topology =
        TopologyDescriptor::standard_two_player([players[0], players[1]], 20_i64.into());
    topology.players = players
        .iter()
        .enumerate()
        .map(|(seat, player)| PlayerTopology {
            seat: SeatId(u32::try_from(seat).unwrap()),
            player: *player,
            starting_life: 20_i64.into(),
        })
        .collect();
    topology.enabled_shared_zones.insert(ZoneKind::Ante);
    let decks = players
        .iter()
        .copied()
        .map(|player| {
            let mut deck = vec![pack.id_for_oracle(FOREST).unwrap(); 15];
            for oracle in hand {
                deck.push(pack.id_for_oracle(oracle).unwrap());
            }
            (player, deck)
        })
        .collect();
    let mut engine = MagicEngine::new_with_topology(
        MatchId(*b"depart-player001"),
        [92; 32],
        pack,
        &topology,
        decks,
        hand.len(),
    )
    .unwrap();
    for player in engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .players
        .values_mut()
    {
        player.unlimited_mana = true;
    }
    reset(&mut engine);
    engine
}

#[path = "player_departure_turn_tests.rs"]
mod turn;

#[path = "player_departure_duration_tests.rs"]
mod durations;

#[path = "player_departure_effect_tests.rs"]
mod effects;

#[path = "player_departure_setup_tests.rs"]
mod setup;

#[path = "player_departure_cast_tests.rs"]
mod casting;

#[path = "player_departure_trigger_tests.rs"]
mod ordering;

#[path = "player_departure_target_tests.rs"]
mod targeting;

#[path = "player_departure_payment_tests.rs"]
mod payments;

#[path = "player_departure_resolution_tests.rs"]
mod resolution;

fn reset(engine: &mut MagicEngine) {
    engine.initial_state = crate::game::share_state(engine.state.clone());
    engine.batches.clear();
    engine.idempotency.clear();
}

fn departing_components(
    engine: &MagicEngine,
    player: PlayerId,
) -> Vec<crate::state::CardComponentId> {
    engine
        .state
        .active_objects()
        .filter(|(id, object)| {
            engine.owner(*id) == Some(player)
                && engine
                    .active_game()
                    .regions
                    .get(object.location.region)
                    .unwrap()
                    .kind
                    != ZoneKind::Ante
        })
        .flat_map(|(_, object)| {
            object
                .representation
                .card_like()
                .into_iter()
                .flat_map(|card| card.components().iter().copied())
        })
        .collect()
}

fn engine_in_context(hand: &[&str], child: bool) -> (MagicEngine, u64) {
    engine_in_context_with_players(hand, child, &[PlayerId(1), PlayerId(2), PlayerId(3)])
}

fn engine_in_context_with_players(
    hand: &[&str],
    child: bool,
    players: &[PlayerId],
) -> (MagicEngine, u64) {
    enter_context(engine_with_hand(players, hand), child, players)
}

fn published_engine_in_context(
    hand: &[&str],
    child: bool,
    players: &[PlayerId],
) -> (MagicEngine, u64) {
    let pack = crate::game::test_support::supported_playtest_pack();
    enter_context(
        engine_with_hand_from_pack(pack, players, hand),
        child,
        players,
    )
}

fn enter_context(mut engine: MagicEngine, child: bool, players: &[PlayerId]) -> (MagicEngine, u64) {
    let mut command = 1;
    if !child {
        return (engine, command);
    }
    let shah = object_in(
        &engine,
        Some(players[0]),
        ZoneKind::Hand,
        "fc04f621-338b-4d4c-bf57-5e5a00d990f0",
    );
    let definition = engine.card_definition(shah);
    let cards = players
        .iter()
        .flat_map(|player| {
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(*player)))
                .iter()
                .copied()
        })
        .filter(|object| engine.card_definition(*object) != definition)
        .collect::<Vec<_>>();
    submit(
        &mut engine,
        players[0],
        &mut command,
        MagicCommand::CastSpell { object: shah },
    );
    for player in players {
        pass(&mut engine, *player, &mut command);
    }
    assert_ne!(engine.state.active_game_id(), engine.state.root_game);
    while let Some(player) = crate::game::mulligan::next_player(&engine) {
        submit(
            &mut engine,
            player,
            &mut command,
            MagicCommand::KeepOpeningHand,
        );
    }
    for card in cards {
        crate::game::tests::instance_isolation::move_card(&mut engine, card, ZoneKind::Hand);
    }
    reset(&mut engine);
    (engine, command)
}

fn return_unused_hands(engine: &mut MagicEngine) {
    let mut requests = Vec::new();
    for player in crate::game::mulligan::players(&engine.state) {
        for object in engine.objects_in(engine.location(ZoneKind::Hand, Some(player))) {
            requests.push(ZoneChangeRequest::move_to(
                *object,
                engine.state.active_game_id(),
                engine.location(ZoneKind::Library, Some(player)),
                RegionPlacement::Bottom,
                ObjectRole::ZoneCard,
            ));
        }
    }
    let batch = engine.zone_batch(&requests).unwrap();
    fixture(engine, vec![MagicEventKind::ZoneChanged(batch)]);
}

fn fixture(engine: &mut MagicEngine, events: Vec<MagicEventKind>) {
    committed(&engine.commit(
        meta(engine, PlayerId(1), 0),
        RulesSource::Rule(RuleTag(997)),
        events,
    ));
    reset(engine);
}

fn permanent(
    engine: &mut MagicEngine,
    owner: PlayerId,
    controller: PlayerId,
    oracle: &str,
) -> ObjectId {
    permanent_with_attachment(engine, owner, controller, oracle, None)
}

fn permanent_with_attachment(
    engine: &mut MagicEngine,
    owner: PlayerId,
    controller: PlayerId,
    oracle: &str,
    attachment: Option<ObjectId>,
) -> ObjectId {
    let card = object_in(engine, Some(owner), ZoneKind::Hand, oracle);
    let timestamp = engine.state.next_timestamp;
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            card,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            ObjectRole::Permanent(PermanentState {
                base_controller: controller,
                controlled_since: timestamp,
                tapped: false,
                tap_state_epoch: timestamp,
                phased_out: false,
                damage: DamageState {
                    marked: 0_i64.into(),
                    deathtouch_sources: Vec::new(),
                    last_marked_at: None,
                },
                battlefield_timestamp: timestamp,
                last_declared_attacker_turn: None,
            }),
        )])
        .unwrap();
    let object = batch.transitions[0].successors[0].object.id;
    let mut events = vec![MagicEventKind::ZoneChanged(batch)];
    if let Some(target) = attachment {
        events.push(MagicEventKind::RelationCreated(RelationState {
            id: engine.state.relations().next_ids(1).unwrap()[0],
            game: engine.state.active_game_id(),
            kind: RelationKind::Attachment,
            from: RelationEndpoint::Object(object),
            to: RelationEndpoint::Object(target),
            source: RulesSource::Rule(RuleTag(997)),
            created_at: timestamp,
            duration: Duration::Permanent,
        }));
    }
    fixture(engine, events);
    object
}

fn control(
    engine: &mut MagicEngine,
    source: ObjectId,
    target: ObjectId,
    creator: PlayerId,
    recipient: PlayerId,
) {
    let id = engine.state.effects().next_ids(1).unwrap()[0];
    fixture(
        engine,
        vec![MagicEventKind::EffectCreated(Box::new(EffectState {
            id,
            game: engine.state.active_game_id(),
            flow: Some(engine.active_flow_id()),
            source: RulesSource::Object(ObjectReference::Live(source)),
            controller: Some(creator),
            created_at: engine.state.next_timestamp,
            duration: Duration::Permanent,
            program: crate::game::query::CORE_SPELL_PROGRAM,
            kind: EffectKind::Continuous(ContinuousEffect {
                affected: AffectedSetPolicy::Locked(vec![ObjectReference::Live(target)]),
                duration_conditions: Vec::new(),
                parts: vec![LayerPart {
                    layer: ContinuousLayer::Control,
                    operation: crate::game::command::SET_CONTROLLER_EFFECT,
                    capture_range: 0..2,
                    timestamp: engine.state.next_timestamp,
                    depends_on: Vec::new(),
                    reads: Vec::new(),
                    writes: Vec::new(),
                }],
            }),
            captured: vec![
                TypedValue::Object(ObjectReference::Live(target)),
                TypedValue::Player(recipient),
            ],
        }))],
    );
}

fn restored_concession(engine: &mut MagicEngine, player: PlayerId, command: u64) {
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .unwrap();
    restored.set_execution_mode(ExecutionMode::Production);
    let meta = meta(engine, player, command);
    crate::fault_capture::arm();
    let result = engine.submit(meta, MagicCommand::Concede);
    let notes = crate::fault_capture::notes();
    crate::fault_capture::disarm();
    assert!(
        matches!(result, MagicOutcome::Committed(_)),
        "{result:?}; {notes:?}"
    );
    assert_eq!(restored.submit(meta, MagicCommand::Concede), result);
    assert_eq!(engine.state, restored.state);
    assert_eq!(engine.batches, restored.batches);
    assert_eq!(engine.submit(meta, MagicCommand::Concede), result);
    // Restore already replays every committed batch and compares the full state.
    let recovered =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .unwrap();
    assert_eq!(recovered.state, engine.state);
}

#[test]
fn nonterminal_departure_removes_owned_cards_but_preserves_ante_and_priority_order() {
    let mut engine = engine();
    let leaver = PlayerId(2);
    let relic = permanent(&mut engine, leaver, PlayerId(1), RELIC);
    let ante = object_in(&engine, Some(leaver), ZoneKind::Hand, BEARS);
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            ante,
            engine.state.root_game,
            engine.location(ZoneKind::Ante, None),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let ante = batch.transitions[0].successors[0].object.id;
    fixture(&mut engine, vec![MagicEventKind::ZoneChanged(batch)]);
    let mut command = 1;
    pass(&mut engine, PlayerId(1), &mut command);
    assert_eq!(engine.priority_holder(), Some(leaver));
    restored_concession(&mut engine, leaver, command);
    command += 1;
    assert_eq!(engine.state.status, MatchStatus::InProgress);
    assert!(engine.state.objects().get(relic).is_none());
    assert!(engine.state.objects().get(ante).is_some());
    for zone in [ZoneKind::Hand, ZoneKind::Library, ZoneKind::Graveyard] {
        assert!(
            engine
                .objects_in(engine.location(zone, Some(leaver)))
                .is_empty()
        );
    }
    assert_eq!(engine.priority_holder(), Some(PlayerId(3)));
    pass(&mut engine, PlayerId(3), &mut command);
    assert_eq!(
        engine.active_flow().turn.phase,
        crate::state::PhaseKind::PrecombatMain
    );
    assert_eq!(engine.priority_holder(), Some(PlayerId(1)));
    pass(&mut engine, PlayerId(1), &mut command);
    assert_eq!(
        engine.active_flow().turn.phase,
        crate::state::PhaseKind::Combat
    );
    assert_eq!(engine.priority_holder(), Some(PlayerId(1)));
}

#[test]
fn departure_ends_control_given_to_the_leaver_not_effects_created_by_them() {
    let mut engine = engine();
    let own = permanent(&mut engine, PlayerId(1), PlayerId(1), BEARS);
    let foreign = permanent(&mut engine, PlayerId(3), PlayerId(3), BEARS);
    let source = permanent(&mut engine, PlayerId(2), PlayerId(2), RELIC);
    let default_controlled = permanent(&mut engine, PlayerId(1), PlayerId(2), RELIC);
    control(&mut engine, source, own, PlayerId(3), PlayerId(2));
    control(&mut engine, source, foreign, PlayerId(2), PlayerId(1));
    assert_eq!(
        engine.current_characteristics(own).unwrap().controller,
        Some(PlayerId(2))
    );
    restored_concession(&mut engine, PlayerId(2), 1);
    assert_eq!(
        engine.current_characteristics(own).unwrap().controller,
        Some(PlayerId(1))
    );
    assert_eq!(
        engine.current_characteristics(foreign).unwrap().controller,
        Some(PlayerId(1))
    );
    assert!(engine.state.objects().get(default_controlled).is_none());
    let exile = object_in(&engine, None, ZoneKind::Exile, RELIC);
    assert_eq!(engine.owner(exile), Some(PlayerId(1)));
    assert_eq!(engine.state.active_effects().count(), 1);
}

#[test]
fn foreign_owned_control_aura_does_not_exile_the_creature_when_its_controller_leaves() {
    let mut engine = engine();
    let bear = permanent(&mut engine, PlayerId(3), PlayerId(3), BEARS);
    let aura = permanent_with_attachment(&mut engine, PlayerId(1), PlayerId(2), AURA, Some(bear));
    assert_eq!(
        engine.current_characteristics(bear).unwrap().controller,
        Some(PlayerId(2))
    );
    restored_concession(&mut engine, PlayerId(2), 1);
    assert_eq!(
        engine.current_characteristics(bear).unwrap().controller,
        Some(PlayerId(3))
    );
    assert!(engine.state.objects().get(aura).is_none());
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
}

#[test]
fn ability_ownership_is_independent_of_source_ownership_during_departure() {
    let mut engine = engine();
    let source = permanent(&mut engine, PlayerId(1), PlayerId(2), RELIC);
    let mut command = 1;
    pass(&mut engine, PlayerId(1), &mut command);
    submit(
        &mut engine,
        PlayerId(2),
        &mut command,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    let ability = engine.stack_objects()[0];
    assert_eq!(engine.owner(ability), Some(PlayerId(2)));
    restored_concession(&mut engine, PlayerId(2), command);
    assert!(engine.stack_objects().is_empty());
    assert!(engine.state.objects().get(ability).is_none());
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
}

#[test]
fn life_total_loss_uses_the_same_immediate_departure_cleanup() {
    let mut engine = engine();
    let relic = permanent(&mut engine, PlayerId(2), PlayerId(1), RELIC);
    let before = engine.player(PlayerId(2)).unwrap().life;
    committed(&engine.commit_with_state_based(
        meta(&engine, PlayerId(1), 1),
        RulesSource::Rule(RuleTag(997)),
        vec![MagicEventKind::LifeChanged {
            game: engine.state.root_game,
            player: PlayerId(2),
            before,
            after: 0_i64.into(),
        }],
        PlayerId(2),
    ));
    assert!(matches!(
        engine.player(PlayerId(2)).unwrap().participation,
        PlayerParticipation::Lost { .. }
    ));
    assert!(engine.state.objects().get(relic).is_none());
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))
            .is_empty()
    );
    assert_eq!(engine.state.status, MatchStatus::InProgress);
    assert_eq!(
        engine.priority_holder(),
        Some(PlayerId(3)),
        "post-action priority cannot return to a player who lost"
    );
}

#[test]
fn departure_uses_current_physical_ownership_after_an_owner_change() {
    let mut engine = engine();
    let relic = permanent(&mut engine, PlayerId(2), PlayerId(2), RELIC);
    let events = crate::game::object_owner::mutations(&engine.state, relic, PlayerId(1)).unwrap();
    fixture(&mut engine, events);
    assert_eq!(engine.owner(relic), Some(PlayerId(1)));
    restored_concession(&mut engine, PlayerId(2), 1);
    assert!(engine.state.objects().get(relic).is_none());
    let exiled = object_in(&engine, None, ZoneKind::Exile, RELIC);
    assert_eq!(engine.owner(exiled), Some(PlayerId(1)));
    assert_eq!(engine.player(PlayerId(2)).unwrap().outside_game.len(), 18);
}

#[test]
fn a_nonterminal_child_concession_leaves_the_parent_and_other_child_players_untouched() {
    child_concession(false);
}

#[test]
fn a_child_active_player_can_leave_and_finish_the_turn_before_the_parent_resumes() {
    child_concession(true);
}

fn child_concession(active: bool) {
    let mut engine = engine();
    let shah = object_in(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Hand,
        "fc04f621-338b-4d4c-bf57-5e5a00d990f0",
    );
    let mut command = 1;
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: shah },
    );
    for player in [PlayerId(1), PlayerId(2), PlayerId(3)] {
        pass(&mut engine, player, &mut command);
    }
    let child = engine.state.active_game_id();
    assert_ne!(child, engine.state.root_game);
    while let Some(player) = crate::game::mulligan::next_player(&engine) {
        submit(
            &mut engine,
            player,
            &mut command,
            MagicCommand::KeepOpeningHand,
        );
    }
    let mut parent = engine
        .state
        .instances
        .get(engine.state.root_game)
        .unwrap()
        .clone();
    let leaver = engine
        .participating_players()
        .into_iter()
        .find(|player| (Some(*player) == engine.active_player()) == active)
        .unwrap();
    let removed = departing_components(&engine, leaver);
    assert_eq!(removed.len(), 14);
    let ante = engine
        .objects_in(engine.location(ZoneKind::Ante, None))
        .to_vec();
    assert_eq!(ante.len(), 3);
    // Physical cards are match-owned. Retirement records outside-game pool
    // membership at the root, not in a child that will later be retired.
    parent
        .players
        .get_mut(&leaver)
        .unwrap()
        .outside_game
        .extend(removed);
    restored_concession(&mut engine, leaver, command);
    command += 1;
    assert_eq!(engine.state.active_game_id(), child);
    assert_eq!(
        engine.state.instances.get(engine.state.root_game),
        Some(&parent)
    );
    assert_eq!(engine.participating_players().len(), 2);
    assert!(
        engine
            .state
            .active_objects()
            .all(|(id, _)| engine.owner(id) != Some(leaver) || ante.contains(&id))
    );
    assert_eq!(
        engine.objects_in(engine.location(ZoneKind::Ante, None)),
        ante
    );
    if active {
        assert_eq!(engine.active_player(), None);
        turn::finish_turn(&mut engine, &mut command);
        assert_eq!(engine.state.active_game_id(), child);
        assert_eq!(
            engine.state.instances.get(engine.state.root_game),
            Some(&parent)
        );
    }
    let second = engine
        .participating_players()
        .into_iter()
        .find(|player| Some(*player) != engine.active_player())
        .unwrap();
    let winner = engine
        .participating_players()
        .into_iter()
        .find(|player| *player != second)
        .unwrap();
    restored_concession(&mut engine, second, command);
    assert_eq!(engine.state.active_game_id(), engine.state.root_game);
    assert_eq!(engine.player(leaver).unwrap().life, 10_i64.into());
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(leaver)))
            .is_empty()
    );
    assert_eq!(engine.player(leaver).unwrap().outside_game.len(), 14);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(second)))
            .len(),
        14
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(winner)))
            .len(),
        17
    );
}
