//! The reference graph's player and public-zone families: life, mana pools,
//! turn usage, participation and ordered zone cards, identical for recipients
//! who cannot tell hidden twins apart.
use super::*;
use crate::state::RegionScope;
use crate::{
    SemanticObjectReference, SemanticParticipation, SemanticReferenceGraph, SemanticZoneState,
};
use std::collections::BTreeMap;
use vizier_content_magic::CardDefId;

const WASTES: &str = "00000000-0000-4000-8000-000000009981";
const ROCK: &str = "00000000-0000-4000-8000-000000009982";
const SHOCK: &str = "00000000-0000-4000-8000-000000009983";
const BEAR: &str = "00000000-0000-4000-8000-000000009984";
const SPARK: &str = "00000000-0000-4000-8000-000000009985";
const BLESSING: &str = "00000000-0000-4000-8000-000000009986";
const WARDEN: &str = "00000000-0000-4000-8000-000000009987";
const HIVE: &str = "00000000-0000-4000-8000-000000009988";
const MIGHT: &str = "00000000-0000-4000-8000-000000009989";
const COCKATRICE: &str = "af354337-424c-4c7e-8ca5-6149261368d2";
const COCKATRICE_CARD: &str = r#"{"oracle_id":"af354337-424c-4c7e-8ca5-6149261368d2","name":"Cockatrice","layout":"normal","mana_cost":"{0}","type_line":"Creature — Cockatrice","oracle_text":"Flying\nWhenever this creature blocks or becomes blocked by a non-Wall creature, destroy that creature at end of combat.","power":"2","toughness":"4","keywords":["Flying"]}"#;
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009981","name":"Player Wastes","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {C}."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009982","name":"Player Rock","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Add {C}."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009983","name":"Player Shock","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Player Shock deals 2 damage to any target."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009984","name":"Player Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009985","name":"Player Spark","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Player Spark deals 1 damage to any target."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009986","name":"Player Blessing","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +1/+2."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009987","name":"Player Warden","layout":"normal","mana_cost":"{0}","type_line":"Creature — Cleric","oracle_text":"Whenever another creature enters, you gain 1 life.","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009988","name":"Player Hive","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: Create a 1/1 colorless Insect artifact creature token with flying named Wasp."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009989","name":"Player Might","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature gets +2/+2 until end of turn."}"#,
);

/// The first player plays a land, casts an artifact and two burn spells at
/// the opponent, then pools mana from the artifact. `library` fills the rest
/// of both libraries, so twins differ only in hidden order.
fn pooled(library: &[&str]) -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let deck = |cards: &[&str]| {
        cards
            .iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("card"))
            .collect::<Vec<_>>()
    };
    let mut first = deck(library);
    first.extend(deck(&[WASTES, ROCK, SHOCK, SPARK]));
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"semantic-player1"),
        [29; 32],
        pack.clone(),
        [(PlayerId(1), first), (PlayerId(2), deck(library))],
        4,
    )
    .expect("engine");
    let mut command = 1;
    let land = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, WASTES);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::PlayLand { object: land },
    );
    let rock = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ROCK);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: rock },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    for burn in [SHOCK, SPARK] {
        let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, burn);
        cast_target(
            &mut engine,
            PlayerId(1),
            &mut command,
            spell,
            Target::Player(PlayerId(2)),
        );
        pass(&mut engine, PlayerId(1), &mut command);
        pass(&mut engine, PlayerId(2), &mut command);
    }
    let rock = object_in(&engine, None, ZoneKind::Battlefield, ROCK);
    let activation = engine
        .available_mana_abilities(PlayerId(1))
        .into_iter()
        .find(|activation| activation.source == rock)
        .expect("rock mana");
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::ActivateManaAbility { activation },
    );
    engine
}

fn rock_handle(engine: &MagicEngine, graph: &SemanticReferenceGraph) -> crate::AnalysisHandle {
    graph
        .battlefield
        .iter()
        .find(|row| row.representation.card_definition() == engine.pack.id_for_oracle(ROCK))
        .expect("rock row")
        .handle
}

#[test]
fn players_export_life_pooled_mana_and_turn_usage() {
    let engine = pooled(&[BEAR; 6]);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).expect("graph");
        let [first, second] = graph.players.as_slice() else {
            panic!("two players");
        };
        assert_eq!((first.id, second.id), (PlayerId(1), PlayerId(2)));
        assert_eq!(first.life, 20.into());
        assert_eq!(second.life, 17.into());
        assert_eq!(second.starting_life, 20.into());
        assert!(
            [first, second]
                .iter()
                .all(|player| player.participation == SemanticParticipation::Playing)
        );
        // The pooled mana names the artifact and its production event.
        let [unit] = first.mana.as_slice() else {
            panic!("one pooled unit");
        };
        assert_eq!(
            unit.source,
            SemanticObjectReference::Present(rock_handle(&engine, &graph))
        );
        assert!(graph.event_order.contains(&unit.produced_by));
        assert!(second.mana.is_empty());
        let usage = &first.turn_usage;
        assert_eq!(usage.turn, graph.history.current_turn);
        assert_eq!(
            (usage.lands_played, usage.spells_cast),
            (1.into(), 3.into())
        );
    }
}

/// The public zone of this kind and owner.
fn zone(
    graph: &SemanticReferenceGraph,
    kind: ZoneKind,
    owner: Option<PlayerId>,
) -> &SemanticZoneState {
    let scope = owner.map_or(RegionScope::Shared, RegionScope::Player);
    graph
        .zones
        .iter()
        .find(|zone| {
            graph.locations.regions.iter().any(|region| {
                region.handle == zone.location.region
                    && region.configuration.kind == kind
                    && region.configuration.scope == scope
            })
        })
        .expect("public zone")
}

#[test]
fn public_zones_export_their_cards_in_order() {
    let engine = pooled(&[BEAR; 6]);
    let card = |oracle| engine.pack.id_for_oracle(oracle);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).expect("graph");
        let graveyard = zone(&graph, ZoneKind::Graveyard, Some(PlayerId(1)));
        // The graveyard lists its top card last.
        assert_eq!(
            graveyard
                .cards
                .iter()
                .map(|row| row.representation.card_definition())
                .collect::<Vec<_>>(),
            [card(SHOCK), card(SPARK)]
        );
        assert!(graveyard.cards.iter().all(|row| {
            row.owner == PlayerId(1)
                && row.location == graveyard.location
                && row.permanent.is_none()
        }));
        assert!(
            zone(&graph, ZoneKind::Graveyard, Some(PlayerId(2)))
                .cards
                .is_empty()
        );
        assert!(zone(&graph, ZoneKind::Exile, None).cards.is_empty());
        // No hidden zone, battlefield or stack appears among public zones.
        assert!(graph.zones.iter().all(|zone| {
            graph.locations.regions.iter().any(|region| {
                region.handle == zone.location.region
                    && !matches!(
                        region.configuration.kind,
                        ZoneKind::Library
                            | ZoneKind::Hand
                            | ZoneKind::Battlefield
                            | ZoneKind::Stack
                    )
            })
        }));
    }
}

#[test]
fn players_and_zones_are_identical_across_hidden_library_twins() {
    let first = pooled(&[BEAR, WASTES, BEAR, ROCK, BEAR, SHOCK]);
    let second = pooled(&[SHOCK, BEAR, ROCK, BEAR, WASTES, BEAR]);
    let public = |engine: &MagicEngine| {
        let graph = engine.semantic_reference_graph(PlayerId(2)).expect("graph");
        (graph.players, graph.zones)
    };
    assert_eq!(public(&first), public(&second));
}

/// The hidden zones as they are, each library from the top and each hand, and
/// each snapshot's successor: the first unused public card of its definition
/// and owner. Identical cards are interchangeable.
pub(super) fn truth(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
) -> crate::SemanticRootHypothesis {
    let mut hypothesis = crate::SemanticRootHypothesis {
        rights: engine
            .recipient_hidden_rights(graph.viewer)
            .expect("rights"),
        ..Default::default()
    };
    let rows = graph
        .battlefield
        .iter()
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        .collect::<Vec<_>>();
    let token = |representation: &crate::SemanticRowRepresentation| representation.is_token();
    for snapshot in graph
        .snapshots
        .iter()
        .filter(|snapshot| !token(&snapshot.representation))
    {
        let successor = rows
            .iter()
            .find(|row| {
                row.owner == snapshot.owner
                    && row.representation.card_definition()
                        == snapshot.representation.card_definition()
                    && !hypothesis
                        .successors
                        .values()
                        .any(|used| *used == row.handle)
            })
            .expect("successor");
        hypothesis
            .successors
            .insert(snapshot.handle, successor.handle);
    }
    for player in [PlayerId(1), PlayerId(2)] {
        let cards = |kind| {
            engine
                .objects_in(engine.location(kind, Some(player)))
                .iter()
                .map(|object| engine.card_definition(*object).expect("card"))
                .collect::<Vec<_>>()
        };
        let mut library = cards(ZoneKind::Library);
        library.reverse();
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(
            player,
            if player == graph.viewer {
                graph
                    .recipient_hand
                    .iter()
                    .map(|card| card.definition)
                    .collect()
            } else {
                cards(ZoneKind::Hand)
            },
        );
    }
    hypothesis
}

/// Each library from the top, and each hand.
fn hidden(
    engine: &MagicEngine,
) -> (
    BTreeMap<PlayerId, Vec<CardDefId>>,
    BTreeMap<PlayerId, Vec<CardDefId>>,
) {
    let hypothesis = truth(
        engine,
        &engine.semantic_reference_graph(PlayerId(1)).expect("graph"),
    );
    (hypothesis.libraries, hypothesis.hands)
}

#[test]
fn a_root_built_from_the_graph_exports_the_same_graph() {
    let engine = pooled(&[BEAR, WASTES, BEAR, ROCK, BEAR, SHOCK]);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).expect("graph");
        let hypothesis = truth(&engine, &graph);
        let root = MagicEngine::from_semantic_graph(
            MatchId(*b"semantic-rooted1"),
            [31; 32],
            engine.pack.clone(),
            &graph,
            &hypothesis,
        )
        .expect("root");
        assert_eq!(
            root.semantic_reference_graph(viewer).expect("root graph"),
            graph
        );
        // The hidden zones are the hypothesis's, in order.
        assert_eq!(hidden(&root), (hypothesis.libraries, hypothesis.hands));
    }
}

/// The next public command: pass priority, or declare no attackers or
/// blockers.
pub(super) fn next_command(engine: &MagicEngine) -> (PlayerId, MagicCommand) {
    let active = engine.active_player().expect("active");
    match engine.active_flow().priority {
        crate::state::PriorityState::Window { holder, .. } => (holder, MagicCommand::PassPriority),
        _ => match engine.active_flow().turn.step {
            Some(StepKind::DeclareAttackers) => (
                active,
                MagicCommand::DeclareAttackers {
                    attacker_defenders: Vec::new(),
                    attackers: Vec::new(),
                    defender: engine.next_player(active),
                    bands: Vec::new(),
                },
            ),
            Some(StepKind::DeclareBlockers) => (
                engine.next_player(active),
                MagicCommand::DeclareBlockers { blocks: Vec::new() },
            ),
            step => panic!("unexpected step {step:?}"),
        },
    }
}

/// Drives the source and a root built from its graph for `viewer` through
/// the end of the next turn with the same public commands, requiring its
/// recipient's graph to stay equal after each one. Other players' private
/// card histories can differ when the root samples indistinguishable copies.
pub(super) fn continues_like(mut source: MagicEngine, viewer: PlayerId) {
    let graph = source.semantic_reference_graph(viewer).expect("graph");
    let mut root = MagicEngine::from_semantic_graph(
        MatchId(*b"semantic-rooted2"),
        [37; 32],
        source.pack.clone(),
        &graph,
        &truth(&source, &graph),
    )
    .expect("root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let (mut next_source, mut next_root) = (1_000, 1_000);
    let end = source.active_flow().turn.ordinal + 2;
    while source.active_flow().turn.ordinal < end {
        let (player, command) = next_command(&source);
        assert_eq!(next_command(&root), (player, command.clone()));
        submit(&mut source, player, &mut next_source, command.clone());
        submit(&mut root, player, &mut next_root, command);
        assert_eq!(
            root.semantic_reference_graph(viewer).expect("root graph"),
            source.semantic_reference_graph(viewer).expect("graph")
        );
    }
}

#[test]
fn a_root_built_from_the_graph_continues_like_its_source() {
    // Draws, mana emptying and turn changes follow the source.
    continues_like(
        pooled(&[BEAR, WASTES, BEAR, ROCK, BEAR, SHOCK]),
        PlayerId(2),
    );
}

#[test]
fn a_root_rejects_unsupported_families_other_packs_and_other_players() {
    let engine = pooled(&[BEAR; 6]);
    let graph = engine.semantic_reference_graph(PlayerId(1)).expect("graph");
    let build = |pack: CardPack, graph, hypothesis: &crate::SemanticRootHypothesis| {
        MagicEngine::from_semantic_graph(MatchId([3; 16]), [3; 32], pack, graph, hypothesis)
    };
    let mut other_players = truth(&engine, &graph);
    other_players.hands.insert(PlayerId(3), Vec::new());
    assert_eq!(
        build(engine.pack.clone(), &graph, &other_players).err(),
        Some(crate::SimulationError::InvalidObservation)
    );
    let other =
        CardPack::from_json_lines(&CARDS.replace("Player Bear", "Player Elk")).expect("other pack");
    assert_eq!(
        build(other, &graph, &truth(&engine, &graph)).err(),
        Some(crate::SimulationError::InvalidObservation)
    );
}

#[test]
fn a_root_built_mid_window_keeps_its_holder_and_passes() {
    let mut source = pooled(&[BEAR; 6]);
    let mut command = 900;
    submit(
        &mut source,
        PlayerId(1),
        &mut command,
        MagicCommand::PassPriority,
    );
    let graph = source.semantic_reference_graph(PlayerId(1)).expect("graph");
    assert_eq!(
        graph.priority,
        crate::SemanticPriorityState::Window {
            holder: PlayerId(2),
            started_with: PlayerId(1),
            passed: vec![PlayerId(1)],
        }
    );
    continues_like(source, PlayerId(1));
}

fn holder(engine: &MagicEngine) -> Option<PlayerId> {
    match engine.active_flow().priority {
        crate::state::PriorityState::Window { holder, .. } => Some(holder),
        _ => None,
    }
}

fn advance_until(engine: &mut MagicEngine, command: &mut u64, stop: impl Fn(&MagicEngine) -> bool) {
    while !stop(engine) {
        let (player, next) = next_command(engine);
        submit(engine, player, command, next);
    }
}

/// Each player casts a bear; on the third turn the first player's bear
/// attacks and the second player's bear blocks, and the first player holds
/// priority in the declare-blockers step.
fn combat_engine() -> MagicEngine {
    combat_engine_with_blocker(BEAR)
}

fn combat_engine_with_blocker(blocker_card: &str) -> MagicEngine {
    let cards = format!("{CARDS}\n{COCKATRICE_CARD}");
    let pack = CardPack::from_json_lines(&cards).expect("pack");
    let bears = vec![pack.id_for_oracle(BEAR).expect("bear"); 8];
    let blockers = vec![pack.id_for_oracle(blocker_card).expect("blocker"); 8];
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"semantic-combat1"),
        [41; 32],
        pack,
        [(PlayerId(1), bears), (PlayerId(2), blockers)],
        2,
    )
    .expect("engine");
    let mut command = 1;
    for (turn, player) in [(1, PlayerId(1)), (2, PlayerId(2))] {
        advance_until(&mut engine, &mut command, |engine| {
            engine.active_flow().turn.ordinal == turn
                && engine.active_flow().turn.phase == crate::state::PhaseKind::PrecombatMain
                && holder(engine) == Some(player)
        });
        let card = if player == PlayerId(1) {
            BEAR
        } else {
            blocker_card
        };
        let bear = object_in(&engine, Some(player), ZoneKind::Hand, card);
        submit(
            &mut engine,
            player,
            &mut command,
            MagicCommand::CastSpell { object: bear },
        );
        let opponent = engine.next_player(player);
        pass(&mut engine, player, &mut command);
        pass(&mut engine, opponent, &mut command);
    }
    let waiting = |step| {
        move |engine: &MagicEngine| {
            engine.active_flow().turn.ordinal == 3
                && engine.active_flow().turn.step == Some(step)
                && holder(engine).is_none()
        }
    };
    advance_until(
        &mut engine,
        &mut command,
        waiting(StepKind::DeclareAttackers),
    );
    let battlefield = |player| {
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .find(|object| engine.rules_query().controller(*object) == Some(player))
            .expect("bear")
    };
    let (attacker, blocker) = (battlefield(PlayerId(1)), battlefield(PlayerId(2)));
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    advance_until(
        &mut engine,
        &mut command,
        waiting(StepKind::DeclareBlockers),
    );
    submit(
        &mut engine,
        PlayerId(2),
        &mut command,
        MagicCommand::DeclareBlockers {
            blocks: vec![crate::BlockAssignment { blocker, attacker }],
        },
    );
    engine
}

#[test]
fn a_root_reexports_cockatrices_linked_combat_trigger() {
    let source = combat_engine_with_blocker(COCKATRICE);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = source.semantic_reference_graph(viewer).expect("graph");
        let [trigger] = graph.stack.as_slice() else {
            panic!("one linked combat trigger: {:?}", graph.stack.len());
        };
        let announcement = trigger.references.triggered.as_ref().expect("trigger");
        assert!(matches!(
            announcement.captures.as_slice(),
            [crate::SemanticTriggerCapture::Object(
                crate::SemanticObjectReference::Present(_)
            )]
        ));
        let root = MagicEngine::from_semantic_graph(
            MatchId(*b"semantic-cockatr"),
            [43; 32],
            source.pack.clone(),
            &graph,
            &truth(&source, &graph),
        )
        .expect("root");
        assert_eq!(
            root.semantic_reference_graph(viewer).expect("re-export"),
            graph
        );
    }
}

#[test]
fn a_root_reexports_cockatrices_scheduled_end_of_combat_trigger() {
    let mut source = combat_engine_with_blocker(COCKATRICE);
    let mut command = 700;
    advance_until(&mut source, &mut command, |engine| {
        engine.active_flow().turn.step == Some(StepKind::EndOfCombat) && holder(engine).is_some()
    });
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = source
            .semantic_reference_graph(viewer)
            .expect("end-of-combat graph");
        assert!(
            graph
                .stack
                .iter()
                .any(
                    |entry| entry.references.triggered.as_ref().is_some_and(|trigger| {
                        trigger.captures.iter().any(|capture| {
                            matches!(capture, crate::SemanticTriggerCapture::Object(_))
                        })
                    })
                )
        );
        let root = MagicEngine::from_semantic_graph(
            MatchId(*b"semantic-cockend"),
            [44; 32],
            source.pack.clone(),
            &graph,
            &truth(&source, &graph),
        )
        .expect("end-of-combat root");
        assert_eq!(
            root.semantic_reference_graph(viewer).expect("re-export"),
            graph
        );
    }
    continues_like(source, PlayerId(1));
}

#[test]
fn a_root_reexports_dragon_whelps_scheduled_end_step_trigger() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let whelp = pack.id_for_name("Dragon Whelp").expect("whelp");
    let mountain = pack.id_for_name("Mountain").expect("mountain");
    let card = |definition, owner, zone| crate::PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![card(whelp, PlayerId(1), ZoneKind::Battlefield)];
    cards.extend((0..4).map(|_| card(mountain, PlayerId(1), ZoneKind::Battlefield)));
    cards.push(card(mountain, PlayerId(2), ZoneKind::Library));
    let mut source = MagicEngine::new_puzzle(
        MatchId(*b"semantic-whelp01"),
        [45; 32],
        pack,
        &crate::PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let object = *source
        .objects_in(source.location(ZoneKind::Battlefield, None))
        .iter()
        .find(|object| source.card_definition(**object) == Some(whelp))
        .expect("whelp permanent");
    let ordinal = source.pack.activated_ability_definitions(whelp)[0].ordinal;
    let mut command = 800;
    for _ in 0..4 {
        let MagicOutcome::SuspendedPayment(payment) = source.submit(
            meta(&source, PlayerId(1), command),
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source: object,
                    ability_ordinal: ordinal,
                },
            },
        ) else {
            panic!("Whelp payment offer");
        };
        committed(&source.submit(
            meta(&source, PlayerId(1), command),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        ));
        command += 1;
        pass(&mut source, PlayerId(1), &mut command);
        pass(&mut source, PlayerId(2), &mut command);
    }
    advance_until(&mut source, &mut command, |engine| {
        engine.active_flow().turn.step == Some(StepKind::End) && holder(engine).is_some()
    });
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = source
            .semantic_reference_graph(viewer)
            .expect("end-step graph");
        assert!(graph.stack.iter().any(|entry| {
            entry.references.triggered.as_ref().is_some_and(|trigger| {
                trigger
                    .captures
                    .iter()
                    .any(|capture| matches!(capture, crate::SemanticTriggerCapture::Object(_)))
            })
        }));
        let root = MagicEngine::from_semantic_graph(
            MatchId(*b"semantic-whelpro"),
            [46; 32],
            source.pack.clone(),
            &graph,
            &truth(&source, &graph),
        )
        .expect("end-step root");
        assert_eq!(
            root.semantic_reference_graph(viewer).expect("re-export"),
            graph
        );
    }
}

#[test]
fn a_root_rebuilds_retained_combat_and_fights_like_its_source() {
    let engine = combat_engine();
    let graph = engine.semantic_reference_graph(PlayerId(1)).expect("graph");
    assert!(graph.combat.is_some());
    assert_eq!(graph.turn.step, Some(StepKind::DeclareBlockers));
    for viewer in [PlayerId(1), PlayerId(2)] {
        continues_like(combat_engine(), viewer);
    }
}

#[test]
fn a_root_can_bind_an_opponents_redacted_draw_to_its_sampled_hand() {
    use crate::state::{HistoryFactKind, ObjectReference};

    let source = combat_engine();
    let viewer = PlayerId(2);
    let drawer = PlayerId(1);
    let graph = source.semantic_reference_graph(viewer).expect("graph");
    let ordinal = graph
        .rules_history
        .iter()
        .find_map(|fact| match &fact.kind {
            HistoryFactKind::Drew {
                player,
                card: None,
                ordinal,
            } if *player == drawer => Some(*ordinal),
            _ => None,
        })
        .expect("redacted opponent draw");
    let mut hypothesis = truth(&source, &graph);
    let hand_len = hypothesis.hands[&drawer].len();
    assert!(hand_len > 0);
    hypothesis
        .drawn_hand_slots
        .insert(drawer, BTreeMap::from([(ordinal, 0)]));
    let root = MagicEngine::from_semantic_graph(
        MatchId(*b"semantic-draw001"),
        [49; 32],
        source.pack.clone(),
        &graph,
        &hypothesis,
    )
    .expect("root");
    let hand = root.objects_in(root.location(ZoneKind::Hand, Some(drawer)));
    assert_eq!(
        crate::game::turn_history::last_drawn_this_turn(root.rules_query(), drawer),
        Some(hand[0])
    );
    assert!(
        root.state
            .active_instance()
            .rules_history
            .facts
            .iter()
            .any(|fact| {
                matches!(
                    &fact.kind,
                    HistoryFactKind::Drew {
                        player,
                        card: Some(ObjectReference::Live(card)),
                        ordinal: drawn,
                    } if *player == drawer && *drawn == ordinal && *card == hand[0]
                )
            })
    );
    assert_eq!(root.semantic_reference_graph(viewer).expect("view"), graph);
    let mut invalid = hypothesis;
    invalid
        .drawn_hand_slots
        .get_mut(&drawer)
        .expect("seat")
        .insert(ordinal, u32::try_from(hand_len).expect("bounded hand"));
    assert_eq!(
        MagicEngine::from_semantic_graph(
            MatchId(*b"semantic-draw002"),
            [49; 32],
            source.pack.clone(),
            &graph,
            &invalid,
        )
        .err(),
        Some(crate::SimulationError::InvalidObservation)
    );
}

#[test]
fn sampled_roots_keep_opponent_draw_bindings_private_and_distinct() {
    use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    use vizier_core::Hash256;

    let source = combat_engine();
    let viewer = PlayerId(2);
    let drawer = PlayerId(1);
    let graph = source.semantic_reference_graph(viewer).expect("graph");
    let cursor = ObservationCursor::new(
        StreamScope {
            session: source.match_id().0,
            recipient: viewer,
            rules: source.pack.ruleset().hash(),
            content: source.pack.canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .expect("cursor");
    let knowledge = source
        .recipient_knowledge_export(viewer, cursor, |player, kind| {
            Some(crate::SemanticLocation {
                region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64),
                container: None,
            })
        })
        .expect("knowledge");
    let bear = source.pack.id_for_oracle(BEAR).expect("bear");
    let decks = BTreeMap::from([(PlayerId(1), vec![bear; 8]), (PlayerId(2), vec![bear; 8])]);
    let rights = source.recipient_hidden_rights(viewer).expect("rights");
    let mut bound = 0;
    for seed in 0_u8..16 {
        let hypothesis = crate::sample_root_hypothesis(
            &source.pack,
            &graph,
            &knowledge,
            &rights,
            &decks,
            [seed; 32],
        )
        .expect("sample");
        let root = MagicEngine::from_semantic_graph(
            MatchId([seed; 16]),
            [seed; 32],
            source.pack.clone(),
            &graph,
            &hypothesis,
        )
        .expect("sampled root");
        assert_eq!(root.semantic_reference_graph(viewer).expect("view"), graph);
        let hand = root.objects_in(root.location(ZoneKind::Hand, Some(drawer)));
        for slot in hypothesis
            .drawn_hand_slots
            .get(&drawer)
            .into_iter()
            .flat_map(BTreeMap::values)
        {
            let object = hand[usize::try_from(*slot).expect("hand slot")];
            assert_eq!(
                crate::game::turn_history::last_drawn_this_turn(root.rules_query(), drawer),
                Some(object)
            );
            bound += 1;
        }
    }
    assert!(bound > 0, "sampled roots should bind some possible draws");
}

/// A bear enchanted by an aura that gives it +1/+2.
fn enchanted_engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let deck = |cards: &[&str]| {
        cards
            .iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("card"))
            .collect::<Vec<_>>()
    };
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"semantic-aura001"),
        [43; 32],
        pack.clone(),
        [
            (PlayerId(1), deck(&[BEAR, BEAR, BEAR, BLESSING, BEAR])),
            (PlayerId(2), deck(&[BEAR; 5])),
        ],
        2,
    )
    .expect("engine");
    let mut command = 1;
    let bear = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BEAR);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: bear },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    let bear = object_in(&engine, None, ZoneKind::Battlefield, BEAR);
    let aura = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BLESSING);
    cast_target(
        &mut engine,
        PlayerId(1),
        &mut command,
        aura,
        Target::Object(bear),
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    engine
}

#[test]
fn a_root_rebuilds_an_attachment_with_its_record() {
    let engine = enchanted_engine();
    let graph = engine.semantic_reference_graph(PlayerId(2)).expect("graph");
    let [relation] = graph.relations.as_slice() else {
        panic!("one stored relation");
    };
    assert_eq!(relation.kind, crate::state::RelationKind::Attachment);
    let bear = graph
        .battlefield
        .iter()
        .find(|row| row.representation.card_definition() == engine.pack.id_for_oracle(BEAR))
        .expect("bear");
    assert_eq!(bear.characteristics.toughness, Some(4.into()));
    for viewer in [PlayerId(1), PlayerId(2)] {
        continues_like(enchanted_engine(), viewer);
    }
}

/// A creature that gains life when another enters, and a bear that just
/// entered, so the trigger waits on the stack.
fn triggered_engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let deck = |cards: &[&str]| {
        cards
            .iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("card"))
            .collect::<Vec<_>>()
    };
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"semantic-trigger"),
        [47; 32],
        pack.clone(),
        [
            (PlayerId(1), deck(&[BEAR, BEAR, BEAR, BEAR, WARDEN])),
            (PlayerId(2), deck(&[BEAR; 5])),
        ],
        2,
    )
    .expect("engine");
    let mut command = 1;
    for oracle in [WARDEN, BEAR] {
        let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
        submit(
            &mut engine,
            PlayerId(1),
            &mut command,
            MagicCommand::CastSpell { object },
        );
        pass(&mut engine, PlayerId(1), &mut command);
        pass(&mut engine, PlayerId(2), &mut command);
    }
    engine
}

#[test]
fn a_root_rebuilds_a_triggered_ability_waiting_on_the_stack() {
    let engine = triggered_engine();
    let graph = engine.semantic_reference_graph(PlayerId(2)).expect("graph");
    let [entry] = graph.stack.as_slice() else {
        panic!("one stack entry: {:?}", graph.stack.len());
    };
    assert!(entry.references.triggered.is_some() && entry.spell.is_none());
    for viewer in [PlayerId(1), PlayerId(2)] {
        continues_like(triggered_engine(), viewer);
    }
}

/// Two Wasp tokens from an artifact and a bear after them. A pump spell
/// targets the first Wasp, and a 1-damage spell kills it in response, so the
/// pump waits on the stack naming a departed token.
fn token_engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let deck = |cards: &[&str]| {
        cards
            .iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("card"))
            .collect::<Vec<_>>()
    };
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"semantic-tokens1"),
        [53; 32],
        pack.clone(),
        [
            (PlayerId(1), deck(&[BEAR, BEAR, SPARK, MIGHT, BEAR, HIVE])),
            (PlayerId(2), deck(&[BEAR; 6])),
        ],
        4,
    )
    .expect("engine");
    let mut command = 1;
    let hive = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, HIVE);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: hive },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    let hive = object_in(&engine, None, ZoneKind::Battlefield, HIVE);
    let definition = engine.pack.id_for_oracle(HIVE).expect("hive");
    let ability_ordinal = engine.pack.activated_ability_definitions(definition)[0].ordinal;
    for _ in 0..2 {
        submit(
            &mut engine,
            PlayerId(1),
            &mut command,
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source: hive,
                    ability_ordinal,
                },
            },
        );
        pass(&mut engine, PlayerId(1), &mut command);
        pass(&mut engine, PlayerId(2), &mut command);
    }
    let bear = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BEAR);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: bear },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    let wasp = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object).is_none())
        .expect("wasp");
    for spell in [MIGHT, SPARK] {
        let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, spell);
        cast_target(
            &mut engine,
            PlayerId(1),
            &mut command,
            object,
            Target::Object(wasp),
        );
    }
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    engine
}

#[test]
fn a_root_creates_tokens_in_place_and_retires_a_departed_one() {
    let engine = token_engine();
    let graph = engine.semantic_reference_graph(PlayerId(2)).expect("graph");
    let tokens = |representation: &crate::SemanticRowRepresentation| representation.is_token();
    // One Wasp remains between the artifact and the bear; the pump on the
    // stack names the other Wasp's snapshot.
    assert_eq!(
        graph
            .battlefield
            .iter()
            .map(|row| tokens(&row.representation))
            .collect::<Vec<_>>(),
        [false, true, false]
    );
    assert_eq!(graph.stack.len(), 1);
    assert!(
        graph
            .snapshots
            .iter()
            .any(|snapshot| tokens(&snapshot.representation))
    );
    // The damage this turn is part of what the recipient knows.
    assert!(graph.rules_history.iter().any(|fact| matches!(
        fact.kind,
        crate::state::HistoryFactKind::Damage {
            recipient: crate::state::HistoryRecipient::Object(_),
            ..
        }
    )));
    for viewer in [PlayerId(1), PlayerId(2)] {
        continues_like(token_engine(), viewer);
    }
    // A missing dependency must reject instead of retrying construction forever.
    let mut cyclic = graph.clone();
    let snapshot = cyclic
        .snapshots
        .iter_mut()
        .find(|snapshot| tokens(&snapshot.representation))
        .unwrap();
    let crate::state::CardSubstrate::Token { created_by, .. } = &mut snapshot
        .representation
        .known_mut()
        .expect("known token")
        .substrate
    else {
        unreachable!()
    };
    *created_by = crate::SemanticObjectReference::Snapshot(snapshot.handle);
    assert_eq!(
        MagicEngine::from_semantic_graph(
            MatchId(*b"semantic-cycle-1"),
            [53; 32],
            engine.pack.clone(),
            &cyclic,
            &truth(&engine, &graph),
        )
        .err(),
        Some(crate::SimulationError::IncompleteKnowledge)
    );
}
