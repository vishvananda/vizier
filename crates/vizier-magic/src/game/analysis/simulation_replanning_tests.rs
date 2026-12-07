//! Public turn-five payment capture reduced without an authoritative checkpoint.

use super::*;
use crate::bot_search::{
    MaterialEvaluator, PrototypePolicyPosition, SearchLimits, SearchPosition, belief_minimax,
};
use crate::state::{ManaKind, OpeningHandState, OpeningHandStatus, PhaseKind};
use crate::{AnalysisIdentity, AnalysisKnownCard, AnalysisPermanentFacts};

const PINGER: &str = "5e961d15-5972-4e4b-9385-1cd7cd7c6bbe";
const TREEFOLK: &str = "b7c0bb85-fb87-4c73-bc1b-7b4dc763c7e8";

fn declared(pack: &CardPack) -> Vec<SimulationDecklist> {
    let mut definitions = Vec::new();
    for (oracle, count) in [
        (COUNTER, 2),
        (BEARS, 6),
        (BOLT, 4),
        (PINGER, 4),
        (MOUNTAIN, 6),
        (ISLAND, 8),
        (FOREST, 6),
        (TREEFOLK, 2),
        (SORCERY, 2),
    ] {
        definitions.extend(std::iter::repeat_n(
            pack.id_for_oracle(oracle).unwrap(),
            count,
        ));
    }
    definitions.sort_unstable();
    [PlayerId(1), PlayerId(2)]
        .map(|player| SimulationDecklist {
            player,
            definitions: definitions.clone(),
        })
        .to_vec()
}

fn player(id: PlayerId) -> SimulationPlayer {
    let own = id == PlayerId(1);
    SimulationPlayer {
        id,
        opening_hand: OpeningHandState {
            starting_size: 7,
            free_mulligans: 0,
            mulligans_taken: 0,
            status: OpeningHandStatus::Kept,
        },
        life: if own { 17 } else { 20 },
        lands_played: i64::from(own),
        cards_drawn: i64::from(own),
        spells_cast: i64::from(!own),
        attacks_declared: 0,
        floating_mana: if own { [0, 1, 0, 0, 0, 0] } else { [0; 6] },
        known_mana_order: own.then_some(vec![ManaKind::Blue]),
    }
}

fn land(
    handle: u64,
    definition: vizier_content_magic::CardDefId,
    owner: PlayerId,
    tapped: bool,
    controlled_since_turn_start: bool,
) -> SimulationPermanent {
    SimulationPermanent {
        handle: AnalysisHandle(handle),
        controlled_since_turn_start,
        facts: AnalysisPermanentFacts {
            identity: AnalysisIdentity::Card(definition),
            owner,
            controller: owner,
            tapped,
            phased_out: false,
            face_down: false,
            damage: 0,
            power: None,
            toughness: None,
            counters: Vec::new(),
            colors: Vec::new(),
        },
    }
}

fn zone(
    kind: ZoneKind,
    owner: Option<PlayerId>,
    count: u32,
    known: Vec<AnalysisKnownCard>,
) -> SimulationZoneKnowledge {
    let positions = if kind == ZoneKind::Graveyard {
        known
            .iter()
            .enumerate()
            .map(|(index, card)| SimulationKnownPosition {
                index: u32::try_from(index).unwrap(),
                card: card.handle,
            })
            .collect()
    } else {
        Vec::new()
    };
    SimulationZoneKnowledge {
        kind,
        owner,
        count,
        known,
        positions,
        allowed_unknown_owners: if matches!(kind, ZoneKind::Hand | ZoneKind::Library) {
            owner.into_iter().collect()
        } else {
            Vec::new()
        },
    }
}

fn captured_payment(pack: &CardPack) -> SimulationObservation {
    let one = PlayerId(1);
    let two = PlayerId(2);
    let id = |oracle| pack.id_for_oracle(oracle).unwrap();
    let hand = [BOLT, BOLT, PINGER, FOREST, FOREST, TREEFOLK]
        .into_iter()
        .enumerate()
        .map(|(index, oracle)| AnalysisKnownCard {
            handle: AnalysisHandle(6 + u64::try_from(index).unwrap()),
            definition: id(oracle),
            owner: one,
        })
        .collect();
    SimulationObservation {
        profile: PROFILE,
        cardpack_hash: pack.canonical_hash(),
        viewer: one,
        players: vec![player(one), player(two)],
        timing: SimulationTiming {
            ordinal: 5,
            active_player: one,
            phase: PhaseKind::PrecombatMain,
            step: None,
            priority_holder: Some(one),
            passed: Vec::new(),
            stack_count: 0,
            combat_active: false,
        },
        battlefield: vec![
            land(1, id(MOUNTAIN), two, false, true),
            land(2, id(MOUNTAIN), two, true, true),
            land(3, id(ISLAND), one, false, true),
            land(4, id(ISLAND), one, false, true),
            land(5, id(ISLAND), one, true, false),
        ],
        combat: None,
        stack: Vec::new(),
        past_permanents: Vec::new(),
        past_spells: Vec::new(),
        target_choice: None,
        payment: Some(SimulationPayment {
            player: one,
            announcement: SimulationAnnouncement::Spell {
                card: AnalysisHandle(8),
            },
            targets: Vec::new(),
            selected: vec![SimulationManaActivation {
                source: AnalysisHandle(5),
                ordinal: 0,
                mana: None,
                sacrifice: None,
                counters_removed: None,
            }],
            floating: Vec::new(),
        }),
        cleanup: None,
        opening_bottom: None,
        memory_basis: SimulationMemoryBasis::StandardMulliganOnly,
        declared_decks: declared(pack),
        zones: vec![
            zone(ZoneKind::Library, Some(one), 31, Vec::new()),
            zone(ZoneKind::Library, Some(two), 31, Vec::new()),
            zone(ZoneKind::Hand, Some(one), 6, hand),
            zone(ZoneKind::Hand, Some(two), 6, Vec::new()),
            zone(ZoneKind::Graveyard, Some(one), 0, Vec::new()),
            zone(
                ZoneKind::Graveyard,
                Some(two),
                1,
                vec![AnalysisKnownCard {
                    handle: AnalysisHandle(12),
                    definition: id(BOLT),
                    owner: two,
                }],
            ),
            zone(ZoneKind::Stack, None, 0, Vec::new()),
            zone(ZoneKind::Exile, None, 0, Vec::new()),
        ],
        ante: false,
        knowledge: SimulationKnowledgeAdmission::Complete,
    }
}

// Original pre-repackaging hypotheses, recorded by Oracle identity rather
// than numeric definition indices or a seed dependent on artifact bytes.
fn pin_replanning_world(pack: &CardPack, hypothesis: &mut SimulationHypothesis) {
    for zone in &mut hypothesis.zones {
        let Some(owner) = zone.owner else { continue };
        if zone.kind == ZoneKind::Hand && owner == PlayerId(1) {
            let handles: &[u64] = match hypothesis.id {
                1 => &[10, 11, 8, 6, 9, 7],
                2 => &[10, 11, 7, 8, 6, 9],
                _ => panic!("unknown counterexample world"),
            };
            zone.cards.sort_by_key(|card| {
                handles
                    .iter()
                    .position(|handle| card.known_handle == Some(AnalysisHandle(*handle)))
                    .expect("observed hand handle")
            });
            continue;
        }
        let oracles: &[&str] = match (hypothesis.id, zone.kind, owner) {
            (1, ZoneKind::Library, PlayerId(1)) => &[
                COUNTER, MOUNTAIN, ISLAND, BEARS, ISLAND, COUNTER, PINGER, ISLAND, BEARS, BEARS,
                FOREST, MOUNTAIN, TREEFOLK, MOUNTAIN, ISLAND, BOLT, PINGER, BEARS, MOUNTAIN, BOLT,
                SORCERY, PINGER, BEARS, SORCERY, FOREST, MOUNTAIN, FOREST, MOUNTAIN, FOREST, BEARS,
                ISLAND,
            ],
            (1, ZoneKind::Library, PlayerId(2)) => &[
                BOLT, PINGER, ISLAND, MOUNTAIN, PINGER, ISLAND, ISLAND, BEARS, ISLAND, FOREST,
                PINGER, BOLT, FOREST, ISLAND, SORCERY, MOUNTAIN, ISLAND, BEARS, BOLT, COUNTER,
                BEARS, MOUNTAIN, COUNTER, BEARS, FOREST, SORCERY, BEARS, FOREST, BEARS, MOUNTAIN,
                FOREST,
            ],
            (1, ZoneKind::Hand, PlayerId(2)) => {
                &[ISLAND, FOREST, TREEFOLK, PINGER, ISLAND, TREEFOLK]
            }
            (2, ZoneKind::Library, PlayerId(1)) => &[
                BEARS, FOREST, MOUNTAIN, ISLAND, ISLAND, MOUNTAIN, MOUNTAIN, COUNTER, BEARS,
                MOUNTAIN, PINGER, FOREST, TREEFOLK, BOLT, BOLT, FOREST, ISLAND, FOREST, PINGER,
                MOUNTAIN, BEARS, COUNTER, SORCERY, BEARS, SORCERY, BEARS, ISLAND, PINGER, MOUNTAIN,
                BEARS, ISLAND,
            ],
            (2, ZoneKind::Library, PlayerId(2)) => &[
                BEARS, ISLAND, FOREST, ISLAND, ISLAND, TREEFOLK, BOLT, ISLAND, COUNTER, BEARS,
                MOUNTAIN, ISLAND, SORCERY, PINGER, BOLT, ISLAND, PINGER, FOREST, BEARS, BEARS,
                FOREST, PINGER, MOUNTAIN, FOREST, FOREST, SORCERY, MOUNTAIN, BEARS, TREEFOLK,
                COUNTER, BOLT,
            ],
            (2, ZoneKind::Hand, PlayerId(2)) => &[MOUNTAIN, BEARS, PINGER, FOREST, ISLAND, ISLAND],
            (_, ZoneKind::Graveyard, _) => continue,
            _ => panic!("unknown counterexample zone"),
        };
        zone.cards = oracles
            .iter()
            .map(|oracle| HypothesisCard {
                definition: pack.id_for_oracle(oracle).expect("counterexample card"),
                owner,
                known_handle: None,
            })
            .collect();
    }
}

#[test]
fn simulation_payment_replanning_does_not_reward_uninformed_cancellation() {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/targeted-spells.vzc"
    )))
    .unwrap();
    let observation = captured_payment(&pack);
    let observed = ObservedSimulationPosition::import(pack.clone(), observation.clone()).unwrap();
    // Pin the original public counterexample's assumed worlds. Sampling mixes
    // the cardpack hash, so repackaging must not change which decision this
    // regression exercises. All assumptions still pass materialization against
    // the same recipient observation and declared deck counts.
    let mut seed = [17; 32];
    seed[..4].copy_from_slice(&1_u32.to_le_bytes());
    let worlds = (1..=2)
        .map(|id| {
            let mut hypothesis =
                sample_hypothesis(&pack, &observation, &observation.declared_decks, seed, id)
                    .unwrap();
            pin_replanning_world(&pack, &mut hypothesis);
            PrototypePolicyPosition::new(observed.materialize(&hypothesis).unwrap())
        })
        .collect::<Vec<_>>();
    let before = worlds
        .iter()
        .map(SearchPosition::transposition_key)
        .collect::<Vec<_>>();
    for world in &worlds {
        assert!(
            world
                .legal_actions(64)
                .unwrap()
                .actions
                .iter()
                .any(|action| action.kind == SimulationActionKind::CancelPayment)
        );
    }
    let report = belief_minimax(
        &worlds,
        &MaterialEvaluator::new(pack),
        PlayerId(1),
        SearchLimits {
            max_depth: 3,
            max_nodes: 1024,
            max_rules_work: 40_960,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert_eq!(report.completed_depth, 3);
    assert!(!report.interrupted);
    let pay = report
        .candidates
        .iter()
        .find(|value| matches!(value.action.kind, SimulationActionKind::PaySource { .. }))
        .unwrap();
    let cancel = report
        .candidates
        .iter()
        .find(|value| value.action.kind == SimulationActionKind::CancelPayment)
        .unwrap();
    assert!(
        cancel.score_sum <= pay.score_sum,
        "cancellation cannot condition the next choice on unknown cards: {:?}",
        report.candidates
    );
    assert!(matches!(
        report.action.unwrap().kind,
        SimulationActionKind::PaySource { .. }
    ));
    assert_eq!(
        before,
        worlds
            .iter()
            .map(SearchPosition::transposition_key)
            .collect::<Vec<_>>()
    );
}

#[path = "simulation_root_budget_tests.rs"]
mod root_budget;
