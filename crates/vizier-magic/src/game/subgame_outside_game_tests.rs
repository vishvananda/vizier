use super::*;
use crate::PendingComponentDecision;
use crate::state::{CardComponentId, CardComponentState, ComponentOrigin};

const RING: &str = "c79b9187-cbfe-43a0-bdc8-4f7e0d215607";
const DRAW: &str = "00000000-0000-4000-8000-000000000187";
const LEAVER: &str = "c0d8fef4-65f4-4769-982d-b397d2b7e977";
const ONULET: &str = "598f948b-bdd3-490f-b3e9-f0f9dc470522";
const OUBLIETTE: &str = "c753e9e3-9374-4e3c-8622-94576a8c1da3";

#[path = "subgame_phasing_tests.rs"]
mod phasing;
#[path = "subgame_removed_card_tests.rs"]
mod removed;
const SOURCES: &str = concat!(
    r#"{"oracle_id":"c753e9e3-9374-4e3c-8622-94576a8c1da3","name":"Oubliette","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Enchantment","oracle_text":"When this enchantment enters, target creature phases out until this enchantment leaves the battlefield. Tap that creature as it phases in this way. (Auras and Equipment phase out with it. While permanents are phased out, they're treated as though they don't exist.)"}"#,
    "\n",
    r#"{"oracle_id":"c79b9187-cbfe-43a0-bdc8-4f7e0d215607","name":"Ring of Ma'rûf","layout":"normal","mana_cost":"{5}","type_line":"Artifact","oracle_text":"{5}, {T}, Exile this artifact: The next time you would draw a card this turn, instead put a card you own from outside the game into your hand."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000187","name":"Draw Device","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: Draw a card."}"#,
    "\n",
    r#"{"oracle_id":"c0d8fef4-65f4-4769-982d-b397d2b7e977","name":"Animate Dead","layout":"normal","mana_cost":"{1}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature card in a graveyard\nWhen this Aura enters, if it's on the battlefield, it loses \"enchant creature card in a graveyard\" and gains \"enchant creature put onto the battlefield with this Aura.\" Return enchanted creature card to the battlefield under your control and attach this Aura to it. When this Aura leaves the battlefield, that creature's controller sacrifices it.\nEnchanted creature gets -1/-0.","keywords":["Enchant"]}"#,
);

fn parent_engine(parent_card: &str) -> (MagicEngine, CardComponentId) {
    let pack = CardPack::subgame_fixture(&format!(
        "{CARDS}\n{SOURCES}\n{}\n{}",
        triggers::ONULET_SOURCE,
        include_str!("../../../../fixtures/cards/subgame.jsonl")
    ))
    .unwrap();
    let card = |oracle| pack.id_for_oracle(oracle).unwrap();
    let mut one = vec![card(FOREST); 5];
    one.extend([
        card(RING),
        card(DRAW),
        card(ONULET),
        card(parent_card),
        card(SHAHRAZAD),
    ]);
    let mut two = vec![card(FOREST); 8];
    two.push(card(SHAHRAZAD));
    let mut engine = MagicEngine::new_with_topology(
        MatchId(*b"subgame-ring-001"),
        [97; 32],
        pack,
        &TopologyDescriptor::standard_two_player([PlayerId(1), PlayerId(2)], 20_i64.into()),
        vec![(PlayerId(1), one), (PlayerId(2), two)],
        1,
    )
    .unwrap();
    let parent = engine.state.root_game;
    engine
        .state
        .instances
        .get_mut(parent)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .life = 21_i64.into();
    engine
        .state
        .instances
        .get_mut(parent)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = true;
    let extra = std::sync::Arc::make_mut(&mut engine.state.components)
        .insert_with(|id| CardComponentState {
            id,
            owner: ComponentOwner::Player(PlayerId(1)),
            definition: engine.pack.id_for_oracle(FOREST).unwrap(),
            origin: ComponentOrigin::OutsideGame,
            current_object: None,
            designations: Vec::new(),
        })
        .unwrap();
    engine
        .state
        .instances
        .get_mut(parent)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .outside_game
        .push(extra);
    (engine, extra)
}

fn setup() -> (MagicEngine, u64, ObjectId, CardComponentId) {
    let (mut engine, extra) = parent_engine(LEAVER);
    let leaver = object_in(&engine, Some(PlayerId(1)), ZoneKind::Library, LEAVER);
    let leaver = super::super::instance_isolation::move_card(&mut engine, leaver, ZoneKind::Hand);
    let onulet = object_in(&engine, Some(PlayerId(1)), ZoneKind::Library, ONULET);
    let onulet =
        super::super::instance_isolation::move_card(&mut engine, onulet, ZoneKind::Graveyard);
    let mut command = 1;
    cast_target(
        &mut engine,
        PlayerId(1),
        &mut command,
        leaver,
        Target::Object(onulet),
    );
    while !engine.stack_objects().is_empty() {
        committed(&resolve(&mut engine, &mut command));
    }
    let leaver = object_in(&engine, None, ZoneKind::Battlefield, LEAVER);
    child_with_ring(&mut engine, &mut command);
    (engine, command, leaver, extra)
}

fn child_with_ring(engine: &mut MagicEngine, command: &mut u64) {
    start(engine, command);
    keep_opening(engine, command);
    let child = engine.state.active_game_id();
    engine
        .state
        .instances
        .get_mut(child)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = true;
    let requests = [RING, DRAW].map(|oracle| {
        ZoneChangeRequest::move_to(
            object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, oracle),
            child,
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            super::super::super::actions::permanent(
                PlayerId(1),
                engine.state.next_timestamp,
                false,
            ),
        )
    });
    let batch = engine.zone_batch(&requests).unwrap();
    commit_fixture_event(engine, command, MagicEventKind::ZoneChanged(batch));
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
}

fn priority(engine: &mut MagicEngine, command: &mut u64, player: PlayerId) {
    for _ in 0..4 {
        let holder = engine.priority_holder().unwrap();
        if holder == player {
            return;
        }
        pass(engine, holder, command);
    }
    panic!("priority did not reach player");
}

fn activate(engine: &mut MagicEngine, command: &mut u64, oracle: &str) {
    priority(engine, command, PlayerId(1));
    let source = object_in(engine, None, ZoneKind::Battlefield, oracle);
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
}

fn resolve(engine: &mut MagicEngine, command: &mut u64) -> MagicOutcome {
    let holder = engine.priority_holder().unwrap();
    pass(engine, holder, command);
    let holder = engine.priority_holder().unwrap();
    let outcome = engine.submit(meta(engine, holder, *command), MagicCommand::PassPriority);
    if matches!(outcome, MagicOutcome::Committed(_)) {
        *command += 1;
    }
    outcome
}

fn subgame_player_view(engine: &MagicEngine, viewer: PlayerId) -> crate::PlayerView {
    let cursor = crate::recipient::ObservationCursor::new(
        crate::recipient::StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: crate::recipient::CURSOR_SCHEMA,
        },
        crate::recipient::Position {
            sequence: 0,
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .unwrap();
    engine
        .player_view(
            &mut crate::ViewerProjection::for_player_view(viewer, 1),
            cursor,
            |player, kind| {
                Some(crate::SemanticLocation {
                    region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            },
        )
        .expect("subgame player view")
}

fn verify_subgame_choice_view(engine: &MagicEngine, choice: &PendingComponentDecision) {
    let graph = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("subgame chooser graph");
    let pending = graph
        .pending_component_choice
        .as_ref()
        .expect("subgame component continuation");
    assert!(pending.requires_enclosing_game);
    let mut definitions = choice
        .candidates
        .iter()
        .map(|id| engine.component_definition(*id).unwrap())
        .collect::<Vec<_>>();
    definitions.sort_unstable();
    assert_eq!(pending.candidates, definitions);
    assert!(graph.recipient_outside_game.is_empty());
    let other = subgame_player_view(engine, PlayerId(2));
    assert!(other.view().component.is_none());
    assert!(
        other.recipient().graph().pending
            && other.recipient().graph().pending_component_choice.is_none()
    );
    let view = subgame_player_view(engine, PlayerId(1));
    assert_eq!(
        view.recipient()
            .graph()
            .pending_component_choice
            .as_ref()
            .unwrap()
            .candidates,
        pending.candidates
    );
    let visible = view.view().component.as_ref().expect("scoped candidates");
    assert_eq!(visible.candidates.len(), choice.candidates.len());
    for (index, component) in choice.candidates.iter().enumerate() {
        assert_eq!(
            engine.player_view_component_command(&view, u32::try_from(index + 1).unwrap()),
            Ok(choice.choose(*component).unwrap())
        );
    }
}

#[test]
fn ring_moves_parent_cards_and_defers_their_triggers_until_after_life_loss() {
    let (mut engine, mut command, leaver, outside) = setup();
    let child = engine.state.active_flow_address();
    let parent = engine
        .state
        .instances
        .get(child.game)
        .unwrap()
        .parent
        .clone()
        .unwrap();
    let parent = crate::state::FlowAddress {
        game: parent.game,
        flow: parent.flow,
    };
    let component = engine
        .state
        .objects()
        .get(leaver)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .components()[0];
    activate(&mut engine, &mut command, RING);
    committed(&resolve(&mut engine, &mut command));
    activate(&mut engine, &mut command, DRAW);
    let MagicOutcome::SuspendedComponent(choice) = resolve(&mut engine, &mut command) else {
        panic!("outside choice");
    };
    assert!(choice.candidates.contains(&component));
    assert!(choice.candidates.contains(&outside));
    verify_subgame_choice_view(&engine, &choice);
    assert!(
        choice
            .candidates
            .iter()
            .all(|id| engine.state.component_owner(*id) == Some(PlayerId(1)))
    );
    assert!(engine.project(PlayerId(2)).component.is_none());
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .unwrap();
    let answer = choice.choose(component).unwrap();
    let answer_meta = meta(&engine, PlayerId(1), command);
    let result = engine.submit(answer_meta, answer.clone());
    committed(&result);
    assert_eq!(restored.submit(answer_meta, answer.clone()), result);
    assert_eq!(restored.submit(answer_meta, answer), result);
    command += 1;
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    assert!(engine.state.objects().get(leaver).is_none());
    let entered = engine
        .state
        .components
        .get(component)
        .unwrap()
        .current_object
        .unwrap();
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .contains(&entered)
    );
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        engine
            .state
            .flow_context(parent)
            .unwrap()
            .flow()
            .pending_triggers
            .len(),
        1
    );
    assert_eq!(
        engine.state.instances.get(parent.game).unwrap().players[&PlayerId(1)]
            .life
            .get(),
        21
    );
    // The replacement prevented an empty-library loss. An ordinary second draw
    // now loses the child through the normal state-based action path.
    activate(&mut engine, &mut command, DRAW);
    committed(&resolve(&mut engine, &mut command));
    assert_eq!(engine.state.active_flow_address(), parent);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 10);
    assert_eq!(engine.stack_objects().len(), 1);
    committed(&resolve(&mut engine, &mut command));
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 10);
    assert_eq!(engine.stack_objects().len(), 1);
    committed(&resolve(&mut engine, &mut command));
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 12);
    let returned = engine
        .state
        .components
        .get(component)
        .unwrap()
        .current_object
        .unwrap();
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
            .contains(&returned)
    );
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn ring_can_use_an_enclosing_outside_pool_and_return_that_card_to_the_parent_library() {
    let (mut engine, mut command, _, outside) = setup();
    let parent = engine.state.root_game;
    activate(&mut engine, &mut command, RING);
    committed(&resolve(&mut engine, &mut command));
    activate(&mut engine, &mut command, DRAW);
    let MagicOutcome::SuspendedComponent(choice) = resolve(&mut engine, &mut command) else {
        panic!("outside choice");
    };
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        choice.choose(outside).unwrap(),
    );
    assert!(
        !engine.state.instances.get(parent).unwrap().players[&PlayerId(1)]
            .outside_game
            .contains(&outside)
    );
    let entered = engine
        .state
        .components
        .get(outside)
        .unwrap()
        .current_object
        .unwrap();
    assert_eq!(
        engine.state.objects().get(entered).unwrap().game,
        engine.state.active_game_id()
    );
    engine.state.validate().unwrap();
    activate(&mut engine, &mut command, DRAW);
    committed(&resolve(&mut engine, &mut command));
    assert_eq!(engine.state.active_game_id(), parent);
    let returned = engine
        .state
        .components
        .get(outside)
        .unwrap()
        .current_object
        .unwrap();
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
            .contains(&returned)
    );
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn outside_card_creation_rolls_back_components_and_hashes_both_games() {
    use crate::state::{EventTransaction, IncrementalStateHash};
    let (engine, _, _, component) = setup();
    let mut events = Vec::new();
    super::super::super::outside_game_entry::append(&engine, &mut events, PlayerId(1), component)
        .unwrap();
    let initial = engine.state.clone();
    let mut state = initial.clone();
    {
        let mut transaction = EventTransaction::new(&mut state, 32);
        let mut staged = Vec::new();
        super::super::super::opening_hands::stage(
            &mut transaction,
            &mut staged,
            events[0].clone(),
            RuleTag(729),
        )
        .unwrap();
        assert!(
            transaction
                .state()
                .components
                .get(component)
                .unwrap()
                .current_object
                .is_some()
        );
        let invalid = MagicEventKind::LifeChanged {
            game: engine.state.active_game_id(),
            player: PlayerId(1),
            before: 999_i64.into(),
            after: 1_i64.into(),
        };
        assert!(
            super::super::super::opening_hands::stage(
                &mut transaction,
                &mut staged,
                invalid,
                RuleTag(729),
            )
            .is_err()
        );
    }
    assert_eq!(state, initial);
    let committed = crate::state::CommittedEvent {
        sequence: state.next_event,
        provenance: crate::state::EventProvenance {
            source: RulesSource::Rule(RuleTag(729)),
            cause: crate::state::CauseRef::Rule(RuleTag(729)),
            parent: None,
            transaction: state.next_transaction,
        },
        visibility: crate::state::VisibilityScope::Private,
        kind: events.remove(0),
    };
    let mut incremental = IncrementalStateHash::from_state(&state);
    crate::state::apply_committed_batch(&mut state, std::slice::from_ref(&committed)).unwrap();
    incremental.refresh_after_batch(&state, &[committed]);
    assert_eq!(incremental.root(), state.canonical_hash());
    state.validate().unwrap();
}
