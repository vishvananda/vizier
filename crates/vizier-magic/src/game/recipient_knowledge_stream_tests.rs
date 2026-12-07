use super::*;
use crate::recipient::knowledge::ZoneKnowledge;
use crate::recipient::knowledge_batch::{BatchError, MemoryCompleteness, RecipientKnowledge};
use crate::recipient::{
    CURSOR_SCHEMA, CursorError, ObservationCursor, ObservationHeader, Position, StreamScope,
};
use crate::state::{PriorityState, StepKind, ZoneKind};
use crate::{
    CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome, SemanticLocation,
    SemanticRegionHandle, Target,
};
use std::collections::BTreeMap;
use vizier_content_magic::CardDefId;
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId};

#[path = "recipient_knowledge_capture_tests.rs"]
mod capture;

const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009921","name":"Test Selection","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Look at the top three cards of target player's library, then put them back in any order. You may have that player shuffle."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009971","name":"Stream Alpha","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009972","name":"Stream Beta","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
);

/// A live game with one recipient stream per player.
struct Stream {
    engine: MagicEngine,
    source: MagicEngine,
    command: u64,
    processed: usize,
    viewers: Vec<(PlayerId, RecipientKnowledge)>,
    records: Vec<Vec<crate::recipient::knowledge_batch::KnowledgeBatch>>,
}

fn scope(viewer: PlayerId) -> StreamScope {
    StreamScope {
        session: [u8::try_from(viewer.0).unwrap(); 16],
        recipient: viewer,
        rules: Hash256::ZERO,
        content: Hash256::ZERO,
        schema: CURSOR_SCHEMA,
    }
}

fn locations(player: PlayerId) -> (SemanticLocation, SemanticLocation) {
    let base = u64::from(player.0) * 10;
    (
        SemanticLocation {
            region: SemanticRegionHandle(base + 1),
            container: None,
        },
        SemanticLocation {
            region: SemanticRegionHandle(base + 2),
            container: None,
        },
    )
}

/// Decks are bottom-to-top; each player keeps one card.
fn stream(first: &[&str]) -> Stream {
    let pack = CardPack::from_json_lines(CARDS).expect("stream pack");
    let deck = |cards: &[&str]| {
        cards
            .iter()
            .map(|suffix| {
                pack.id_for_oracle(&format!("00000000-0000-4000-8000-{suffix:0>12}"))
                    .expect("card")
            })
            .collect::<Vec<_>>()
    };
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([2; 16]),
        [9; 32],
        pack.clone(),
        [
            (PlayerId(1), deck(first)),
            (PlayerId(2), deck(&["9971"; 8])),
        ],
        1,
    )
    .expect("engine");
    // Each stream starts from a fresh export, so a player knows their own hand.
    let viewers = [PlayerId(1), PlayerId(2)]
        .map(|viewer| {
            let cursor = ObservationCursor::new(
                scope(viewer),
                Position {
                    sequence: 0,
                    digest: Hash256::ZERO,
                },
            )
            .unwrap();
            (viewer, export(&engine, viewer, cursor))
        })
        .to_vec();
    Stream {
        source: crate::game::recipient_committed_replay::capture_engine(&engine),
        engine,
        command: 1,
        processed: 0,
        viewers,
        records: vec![Vec::new(), Vec::new()],
    }
}

fn export(engine: &MagicEngine, viewer: PlayerId, cursor: ObservationCursor) -> RecipientKnowledge {
    engine
        .recipient_knowledge_export(viewer, cursor, |player, kind| {
            let (library, hand) = locations(player);
            match kind {
                ZoneKind::Library => Some(library),
                ZoneKind::Hand => Some(hand),
                _ => None,
            }
        })
        .unwrap()
}

/// Every position and remembered copy of the fresh zone is also known to the
/// accumulated one.
fn refines(accumulated: &ZoneKnowledge, fresh: &ZoneKnowledge) -> bool {
    let (accumulated, fresh) = (accumulated.record(), fresh.record());
    accumulated.count == fresh.count
        && fresh
            .positions
            .iter()
            .all(|(position, card)| accumulated.positions.get(position) == Some(card))
        && fresh
            .minimum
            .iter()
            .all(|(card, count)| accumulated.minimum.get(card).copied().unwrap_or(0) >= *count)
}

fn hand(engine: &MagicEngine, player: PlayerId) -> BTreeMap<CardDefId, u32> {
    let mut cards = BTreeMap::new();
    for object in engine.objects_in(engine.location(ZoneKind::Hand, Some(player))) {
        *cards
            .entry(engine.card_definition(*object).expect("card"))
            .or_default() += 1;
    }
    cards
}

fn truth(engine: &MagicEngine, player: PlayerId) -> Vec<CardDefId> {
    engine
        .objects_in(engine.location(ZoneKind::Library, Some(player)))
        .iter()
        .rev()
        .map(|object| engine.card_definition(*object).expect("card"))
        .collect()
}

impl Stream {
    fn meta(&self, player: PlayerId) -> MagicCommandMeta {
        MagicCommandMeta {
            match_id: self.engine.match_id(),
            command_id: ClientCommandId(self.command),
            actor: ActorId(100 + u64::from(player.0)),
            player,
            base_revision: self.engine.state.revision,
            origin: CommandOrigin::Player,
        }
    }

    /// Feeds every new batch to both recipients and checks their knowledge.
    fn deliver(&mut self) {
        let batches = self.engine.batches()[self.processed..].to_vec();
        self.processed = self.engine.batches().len();
        for batch in &batches {
            let mut advanced = None;
            for (index, (viewer, knowledge)) in self.viewers.iter_mut().enumerate() {
                let (next, records) = self
                    .source
                    .capture_knowledge_and_advance(*viewer, batch)
                    .unwrap();
                let header = ObservationHeader::for_payload(
                    scope(*viewer),
                    knowledge.cursor().record().head,
                    &records,
                )
                .unwrap();
                assert_eq!(knowledge.apply_batch(header, &records), Ok(true));
                // A duplicate delivery changes nothing.
                assert_eq!(knowledge.apply_batch(header, &records), Ok(false));
                self.records[index].push(records);
                for player in [PlayerId(1), PlayerId(2)] {
                    assert!(
                        knowledge
                            .library(player)
                            .unwrap()
                            .permits_order(&truth(&next, player)),
                        "viewer {viewer:?} excluded {player:?}'s library"
                    );
                    assert_eq!(
                        knowledge.hand(player).unwrap().record().count,
                        u32::try_from(
                            next.objects_in(next.location(ZoneKind::Hand, Some(player)))
                                .len()
                        )
                        .unwrap()
                    );
                }
                advanced = Some(next);
            }
            self.source = advanced.unwrap();
        }
    }

    /// A fresh export now admits the true zones, and the accumulated stream
    /// knows everything it does.
    fn check_exports(&self) {
        for (viewer, knowledge) in &self.viewers {
            let fresh = export(&self.engine, *viewer, *knowledge.cursor());
            for player in [PlayerId(1), PlayerId(2)] {
                let library = fresh.library(player).unwrap();
                assert!(library.permits_order(&truth(&self.engine, player)));
                assert!(
                    refines(knowledge.library(player).unwrap(), library),
                    "viewer {viewer:?} player {player:?}\nacc {:?}\nfresh {:?}",
                    knowledge.library(player).unwrap().record(),
                    library.record()
                );
                let held = fresh.hand(player).unwrap();
                let truth = hand(&self.engine, player);
                assert!(
                    held.record()
                        .minimum
                        .iter()
                        .all(|(card, count)| { truth.get(card).copied().unwrap_or(0) >= *count })
                );
                assert!(refines(knowledge.hand(player).unwrap(), held));
                // A player sees exactly their own hand.
                if player == *viewer {
                    assert_eq!(held.record().minimum, truth);
                }
            }
        }
    }

    fn submit(&mut self, player: PlayerId, command: MagicCommand) -> MagicOutcome {
        let outcome = self.engine.submit(self.meta(player), command);
        self.deliver();
        self.check_exports();
        outcome
    }

    fn commit(&mut self, player: PlayerId, command: MagicCommand) {
        let outcome = self.submit(player, command);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        self.command += 1;
    }

    fn pass_turns(&mut self, turns: u64) {
        let target = self.engine.active_flow().turn.ordinal + turns;
        while self.engine.active_flow().turn.ordinal < target {
            let active = self.engine.active_player().expect("active");
            match self.engine.active_flow().priority {
                PriorityState::Window { holder, .. } => {
                    self.commit(holder, MagicCommand::PassPriority);
                }
                _ => match self.engine.active_flow().turn.step {
                    Some(StepKind::DeclareAttackers) => self.commit(
                        active,
                        MagicCommand::DeclareAttackers {
                            attacker_defenders: Vec::new(),
                            attackers: Vec::new(),
                            defender: self.engine.next_player(active),
                            bands: Vec::new(),
                        },
                    ),
                    Some(StepKind::DeclareBlockers) => {
                        let defender = self.engine.next_player(active);
                        self.commit(
                            defender,
                            MagicCommand::DeclareBlockers { blocks: Vec::new() },
                        );
                    }
                    step => panic!("unexpected step {step:?}"),
                },
            }
        }
    }

    /// Resolves a selection on the first player's library, keeping the order.
    fn select(&mut self) {
        let (p1, p2) = (PlayerId(1), PlayerId(2));
        let spell = self
            .engine
            .objects_in(self.engine.location(ZoneKind::Hand, Some(p1)))[0];
        let MagicOutcome::Suspended(targets) =
            self.submit(p1, MagicCommand::CastSpell { object: spell })
        else {
            panic!("selection target");
        };
        let answer = targets
            .choose_single(Target::Player(p1))
            .expect("own library");
        let outcome = self.submit(p1, answer);
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
        self.command += 1;
        self.commit(p1, MagicCommand::PassPriority);
        let mut outcome = self.submit(p2, MagicCommand::PassPriority);
        for _ in 0..2 {
            let MagicOutcome::SuspendedObjectChoice(order) = outcome else {
                panic!("order choice: {outcome:?}");
            };
            outcome = self.submit(p1, order.choose(order.candidates[0]).expect("offered"));
        }
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        let finish = self
            .engine
            .pending_object_choice_decision()
            .expect("shuffle choice after the reorder commits");
        let outcome = self.submit(p1, finish.cancel());
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
        self.command += 1;
    }
}

#[test]
fn streamed_batches_keep_every_recipients_libraries_permitted() {
    let deck = [
        "9971", "9972", "9971", "9972", "9971", "9972", "9971", "9921",
    ];
    let mut game = stream(&deck);
    game.select();
    // The chooser now knows the top three positions; the opponent does not.
    let chooser = game.viewers[0].1.library(PlayerId(1)).unwrap();
    assert_eq!(chooser.record().positions.len(), 3);
    let opponent = game.viewers[1].1.library(PlayerId(1)).unwrap();
    assert!(opponent.record().positions.is_empty());
    game.pass_turns(4);
    // The first player's draws took known cards, so the chooser needs no
    // allowance and knows them in hand, while the opponent keeps one
    // allowance per hidden draw.
    let (chooser, opponent) = (&game.viewers[0].1, &game.viewers[1].1);
    assert_eq!(chooser.library(PlayerId(1)).unwrap().record().withdrawn, 0);
    let drawn = opponent.library(PlayerId(1)).unwrap().record().withdrawn;
    assert!(drawn > 0);
    assert!(
        opponent
            .hand(PlayerId(1))
            .unwrap()
            .record()
            .minimum
            .is_empty()
    );
    let known = chooser.hand(PlayerId(1)).unwrap().record();
    assert_eq!(known.minimum.values().sum::<u32>(), drawn);
}

#[test]
fn hidden_library_twins_stream_identical_records_to_the_opponent() {
    let mut first = stream(&[
        "9971", "9972", "9971", "9972", "9971", "9972", "9971", "9921",
    ]);
    let mut second = stream(&[
        "9972", "9971", "9972", "9971", "9972", "9971", "9972", "9921",
    ]);
    for game in [&mut first, &mut second] {
        game.select();
        game.pass_turns(3);
    }
    assert_eq!(first.records[1], second.records[1]);
    assert_ne!(first.records[0], second.records[0]);
}

#[test]
fn journal_truncation_preserves_view_metadata() {
    let mut game = stream(&[
        "9971", "9972", "9971", "9972", "9971", "9972", "9971", "9921",
    ]);
    game.select();
    let viewer = PlayerId(2);
    let cursor = *game.viewers[1].1.cursor();
    let before = export(&game.engine, viewer, cursor);
    let priority = game.engine.project(viewer).priority;
    assert_eq!(before.memory(), MemoryCompleteness::Absent);
    game.engine.batches.clear();
    assert_eq!(export(&game.engine, viewer, cursor), before);
    assert_eq!(game.engine.project(viewer).priority, priority);
}

#[test]
fn a_gap_in_the_stream_rejects_without_changing_knowledge() {
    let mut game = stream(&["9971", "9972", "9971", "9972", "9921"]);
    let (viewer, knowledge) = &mut game.viewers[1];
    let before = knowledge.clone();
    let records = crate::recipient::knowledge_batch::KnowledgeBatch::default();
    let skipped = Position {
        sequence: 1,
        digest: Hash256::ZERO,
    };
    let header = ObservationHeader::for_payload(scope(*viewer), skipped, &records).unwrap();
    assert_eq!(
        knowledge.apply_batch(header, &records),
        Err(BatchError::Cursor(CursorError::Gap))
    );
    assert_eq!(*knowledge, before);
}

#[test]
fn fresh_exports_keep_current_rights_and_hide_hidden_twins() {
    let deck = [
        "9971", "9972", "9971", "9972", "9971", "9972", "9971", "9921",
    ];
    let mut game = stream(&deck);
    game.select();
    // The chooser's grants still show the top three; the opponent has none.
    let chooser = export(&game.engine, PlayerId(1), *game.viewers[0].1.cursor());
    assert_eq!(
        chooser
            .library(PlayerId(1))
            .unwrap()
            .record()
            .positions
            .len(),
        3
    );
    let opponent = export(&game.engine, PlayerId(2), *game.viewers[1].1.cursor());
    // Mid-game exports hold current rights only.
    assert_eq!(opponent.memory(), MemoryCompleteness::Absent);
    assert_eq!(game.viewers[1].1.memory(), MemoryCompleteness::Complete);
    assert!(
        opponent
            .library(PlayerId(1))
            .unwrap()
            .record()
            .positions
            .is_empty()
    );

    let mut twin = stream(&[
        "9972", "9971", "9972", "9971", "9972", "9971", "9972", "9921",
    ]);
    twin.select();
    let twin_opponent = export(&twin.engine, PlayerId(2), *twin.viewers[1].1.cursor());
    let twin_chooser = export(&twin.engine, PlayerId(1), *twin.viewers[0].1.cursor());
    assert_eq!(opponent, twin_opponent);
    assert_ne!(chooser, twin_chooser);
}

#[test]
fn a_fresh_export_resumes_the_stream_mid_game() {
    let deck = [
        "9971", "9972", "9971", "9972", "9971", "9972", "9971", "9921",
    ];
    let mut game = stream(&deck);
    game.select();
    game.pass_turns(1);
    // Reconnect both recipients from exports; later batches still apply.
    let mut resumed = 0;
    for (viewer, knowledge) in &mut game.viewers {
        *knowledge = export(&game.engine, *viewer, *knowledge.cursor());
        resumed = knowledge.cursor().record().head.sequence;
    }
    game.pass_turns(3);
    // Memory accumulates from where each recipient reconnected.
    for (_, knowledge) in &game.viewers {
        assert_eq!(
            knowledge.memory(),
            MemoryCompleteness::AccumulatedFrom(resumed)
        );
    }
}

/// Each player's full decklist as the fixture dealt it.
fn decklists(engine: &MagicEngine, first: &[&str]) -> BTreeMap<PlayerId, Vec<CardDefId>> {
    let deck = |cards: &[&str]| {
        cards
            .iter()
            .map(|suffix| {
                engine
                    .pack
                    .id_for_oracle(&format!("00000000-0000-4000-8000-{suffix:0>12}"))
                    .expect("card")
            })
            .collect::<Vec<_>>()
    };
    BTreeMap::from([
        (PlayerId(1), deck(first)),
        (PlayerId(2), deck(&["9971"; 8])),
    ])
}

fn sorted(mut cards: Vec<CardDefId>) -> Vec<CardDefId> {
    cards.sort_unstable();
    cards
}

fn held(engine: &MagicEngine, player: PlayerId) -> Vec<CardDefId> {
    engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .iter()
        .map(|object| engine.card_definition(*object).expect("card"))
        .collect()
}

#[test]
fn sampled_hypotheses_keep_knowledge_and_build_equivalent_roots() {
    let deck = [
        "9971", "9972", "9971", "9972", "9971", "9972", "9971", "9921",
    ];
    let mut game = stream(&deck);
    game.select();
    let lists = decklists(&game.engine, &deck);
    let knowledge = &game.viewers[0].1;
    let graph = game
        .engine
        .semantic_reference_graph(PlayerId(1))
        .expect("graph");
    let library = truth(&game.engine, PlayerId(1));
    let rights = game
        .engine
        .recipient_hidden_rights(PlayerId(1))
        .expect("rights");
    // The chooser keeps a right to see the three cards it ordered.
    assert_eq!(rights[&PlayerId(1)].library_positions.len(), 3);
    let mut orders = std::collections::BTreeSet::new();
    for seed in 0..8 {
        let hypothesis = crate::sample_root_hypothesis(
            &game.engine.pack,
            &graph,
            knowledge,
            &rights,
            &lists,
            [seed; 32],
        )
        .expect("hypothesis");
        // The chooser's granted top three and own hand hold in every sample;
        // the opponent's hand keeps only its count.
        assert_eq!(hypothesis.libraries[&PlayerId(1)][..3], library[..3]);
        assert_eq!(
            sorted(hypothesis.hands[&PlayerId(1)].clone()),
            sorted(held(&game.engine, PlayerId(1)))
        );
        assert_eq!(
            hypothesis.hands[&PlayerId(2)].len(),
            held(&game.engine, PlayerId(2)).len()
        );
        orders.insert(hypothesis.libraries[&PlayerId(1)].clone());
        // Every sample builds a root the recipient cannot tell apart.
        let root = MagicEngine::from_semantic_graph(
            MatchId([7; 16]),
            [seed; 32],
            game.engine.pack.clone(),
            &graph,
            &hypothesis,
        )
        .expect("root");
        assert_eq!(
            root.semantic_reference_graph(PlayerId(1))
                .expect("root graph"),
            graph
        );
    }
    // The hidden order below the known top varies between samples.
    assert!(orders.len() > 1);

    // A decklist that cannot cover the cards the graph shows rejects.
    let mut short = lists;
    short.get_mut(&PlayerId(1)).expect("deck").pop();
    assert_eq!(
        crate::sample_root_hypothesis(
            &game.engine.pack,
            &graph,
            knowledge,
            &rights,
            &short,
            [0; 32]
        )
        .err(),
        Some(crate::SimulationError::InvalidObservation)
    );
}
