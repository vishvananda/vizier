//! Exercise printed library selections with independent, wire-decoded roots.
use crate::common::{issued, issued_payment, region, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use std::collections::BTreeSet;
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{CardObservation, MagicEventKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ObjectGroupChoiceKind, PuzzleCard, PuzzleSetup,
    SimulationError,
};

pub(super) const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
pub(super) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(super) const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
pub(super) const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
pub(super) const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
pub(super) const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

pub(super) struct Case {
    pub source: &'static str,
    pub spell: &'static str,
    pub mana: usize,
    pub gain: Option<&'static str>,
    /// In library order, bottom first. Island sits just below this window.
    pub window: &'static [&'static str],
    pub cap: u32,
}

fn play(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        *id = game.pending_command_id().unwrap().0;
        let paid = issued_payment(game, &payment, ClientCommandId(*id));
        assert!(matches!(paid, MagicOutcome::Committed(_)), "{paid:?}");
        *id += 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
}

fn pass(game: &mut MagicEngine, id: &mut u64, player: PlayerId) -> MagicOutcome {
    issued(game, id, player, &MagicCommand::PassPriority)
}

impl Case {
    fn setup(&self) -> MagicEngine {
        let pack = wire_pack(self.source);
        let mut cards = Vec::new();
        let mut add = |name, owner, zone| {
            cards.push(PuzzleCard {
                definition: pack.id_for_oracle(name).unwrap(),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            });
        };
        for _ in 0..self.mana {
            add(FOREST, A, ZoneKind::Battlefield);
        }
        if let Some(gain) = self.gain {
            add(gain, A, ZoneKind::Hand);
        }
        add(self.spell, A, ZoneKind::Hand);
        add(ISLAND, A, ZoneKind::Library);
        for name in self.window {
            add(name, A, ZoneKind::Library);
        }
        add(BEAR, B, ZoneKind::Library);
        MagicEngine::new_puzzle(
            MatchId([98; 16]),
            [98; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap()
    }

    /// Start both recipients before priority passes. The nonchoosing seat
    /// can reach the private wait but must not receive the other seat's menu.
    pub(super) fn exercise(&self, picks: &[&str], check: impl Fn(&MagicEngine)) {
        let mut host = self.setup();
        let mut id = 1;
        if let Some(gain) = self.gain {
            play(&mut host, &mut id, gain);
            assert!(matches!(
                pass(&mut host, &mut id, A),
                MagicOutcome::Committed(_)
            ));
            assert!(matches!(
                pass(&mut host, &mut id, B),
                MagicOutcome::Committed(_)
            ));
        }
        for viewer in [A, B] {
            let mut game = root(&host, viewer).unwrap();
            let mut id = 100;
            play(&mut game, &mut id, self.spell);
            assert!(matches!(
                pass(&mut game, &mut id, A),
                MagicOutcome::Committed(_)
            ));
            let pending = pass(&mut game, &mut id, B);
            assert!(
                matches!(pending, MagicOutcome::SuspendedObjectGroup(_)),
                "{pending:?}"
            );
            let wait = root_with_graph(&game, B, |graph| {
                assert!(graph.pending);
                assert!(graph.pending_object_group.is_none());
                assert!(graph.visible_library.is_empty());
            });
            assert!(matches!(wait, Err(SimulationError::IncompleteKnowledge)));
            let mut chooser = root_with_graph(&game, A, |graph| {
                let group = graph.pending_object_group.as_ref().unwrap();
                assert_eq!(group.decision_player, A);
                assert_eq!((group.minimum, group.maximum), (0, self.cap));
                assert_eq!(group.kind, ObjectGroupChoiceKind::LibrarySelection);
                assert!(!group.ordered);
                // The ineligible instant is also looked at, without a choice handle.
                assert_eq!(group.candidates.len(), self.window.len() - 1);
                assert_eq!(group.inspected.len(), group.candidates.len());
                let mut window = group
                    .inspected
                    .iter()
                    .map(|row| (row.depth.unwrap(), row.definition))
                    .chain(
                        graph
                            .visible_library
                            .iter()
                            .map(|row| (row.depth, row.definition)),
                    )
                    .collect::<Vec<_>>();
                window.sort_unstable_by_key(|pair| pair.0);
                let expected = self
                    .window
                    .iter()
                    .rev()
                    .enumerate()
                    .map(|(depth, name)| {
                        (
                            u32::try_from(depth).unwrap(),
                            game.card_pack().id_for_oracle(name).unwrap(),
                        )
                    })
                    .collect::<Vec<_>>();
                assert_eq!(window, expected);
            })
            .unwrap();
            assert!(
                root_with_graph(&game, A, |graph| {
                    let group = graph.pending_object_group.as_mut().unwrap();
                    group.inspected[0].depth = Some(1000);
                })
                .is_err()
            );
            assert!(
                root_with_graph(&game, A, |graph| {
                    graph.pending_object_group.as_mut().unwrap().maximum += 1;
                })
                .is_err()
            );
            for current in [&mut game, &mut chooser] {
                self.answer(current, picks);
                check(current);
                for player in [A, B] {
                    check(&root(current, player).unwrap());
                }
            }
        }
    }

    fn answer(&self, game: &mut MagicEngine, picks: &[&str]) {
        let card = |name| object_in(game, Some(A), ZoneKind::Library, name);
        let decision = game.pending_object_group_decision().unwrap();
        assert_eq!(decision.authority, A);
        assert_eq!((decision.minimum, decision.maximum), (0, self.cap));
        assert!(decision.choose(vec![card(ISLAND)]).is_none());
        assert!(decision.choose(vec![card(SHOCK)]).is_none());
        assert!(decision.choose(vec![card(BEAR), card(BEAR)]).is_none());
        assert!(decision.choose(decision.candidates.clone()).is_none());
        assert!(decision.choose(vec![]).is_some());
        let selected = picks.iter().map(|name| card(name)).collect::<Vec<_>>();
        let before = region(game, A, ZoneKind::Library);
        let rest = before[1..]
            .iter()
            .copied()
            .filter(|object| !selected.contains(object))
            .collect::<BTreeSet<_>>();
        let command = decision.choose(selected.clone()).unwrap();
        let mut id = game.pending_command_id().unwrap().0;
        let outcome = issued(game, &mut id, A, &command);
        let MagicOutcome::Committed(batch) = outcome else {
            panic!("library answer {outcome:?}");
        };
        let same = |cards: &[ObjectId]| {
            cards.len() == selected.len() && selected.iter().all(|card| cards.contains(card))
        };
        for player in [A, B] {
            assert!(batch.events.iter().any(|event| {
                let MagicEventKind::ObjectKnowledgeGranted {
                    viewer,
                    grants,
                    observation,
                    ..
                } = &event.kind
                else {
                    return false;
                };
                *viewer == player
                    && (player == B || *observation == Some(CardObservation::Revealed))
                    && same(&grants.iter().map(|row| row.object).collect::<Vec<_>>())
            }));
        }
        let random = batch
            .events
            .iter()
            .find_map(|event| {
                if let MagicEventKind::RegionRandomSelection(sample) = &event.kind {
                    Some(sample)
                } else {
                    None
                }
            })
            .expect("random placement of the unselected cards");
        assert_eq!(
            random.candidates.iter().copied().collect::<BTreeSet<_>>(),
            rest
        );
        let after = region(game, A, ZoneKind::Library);
        assert_eq!(
            after.last(),
            before.first(),
            "next unobserved card stays on top"
        );
        assert_eq!(after.len(), rest.len() + 1);
        assert_eq!(
            after[..rest.len()].iter().copied().collect::<BTreeSet<_>>(),
            rest
        );
        assert!(after[..rest.len()].iter().rev().eq(&random.selected));
    }
}
