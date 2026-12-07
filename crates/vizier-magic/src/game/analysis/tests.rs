use super::*;
use crate::game::tests::instance_isolation::move_card;
use crate::game::{AnalysisCardSlot, AnalysisIdentity};
use crate::state::{CounterKindId, GameInt, ObjectRole, ZoneKind};
use crate::{CardPack, MagicEngine};
use vizier_core::{EventSeq, MatchId, ObjectId, StateRevision};

const BASIC: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/analysis/printed-combat.jsonl"
));
const KEYWORDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000091","name":"Analysis Flier","layout":"normal","mana_cost":"{3}{U}","type_line":"Creature — Bird","oracle_text":"Flying","keywords":["Flying"],"power":"3","toughness":"3"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000092","name":"Analysis Spider","layout":"normal","mana_cost":"{3}{G}","type_line":"Creature — Spider","oracle_text":"Reach","keywords":["Reach"],"power":"2","toughness":"4"}"#,
);
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const FLIER: &str = "00000000-0000-4000-8000-000000000091";
const SPIDER: &str = "00000000-0000-4000-8000-000000000092";

fn engine(twin: bool) -> MagicEngine {
    let pack = crate::game::test_support::oracle_fixture_pack(&format!("{BASIC}\n{KEYWORDS}"));
    let board = [FOREST, BEARS, FLIER, SPIDER].map(|id| pack.id_for_oracle(id).unwrap());
    let mut hand = board.to_vec();
    if twin {
        hand.reverse();
    }
    let mut deck = vec![
        pack.id_for_oracle(if twin { BEARS } else { FOREST })
            .unwrap();
        3
    ];
    deck.extend(hand);
    MagicEngine::new_with_opening_hands(
        MatchId([if twin { 2 } else { 1 }; 16]),
        [if twin { 8 } else { 3 }; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        4,
    )
    .unwrap()
}

fn battlefield(engine: &mut MagicEngine, player: PlayerId, oracle: &str) -> ObjectId {
    let id = engine.pack.id_for_oracle(oracle).unwrap();
    let object = *engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .iter()
        .find(|object| engine.card_definition(**object) == Some(id))
        .unwrap();
    move_card(engine, object, ZoneKind::Battlefield)
}

fn query(
    observation: &CombatAnalysisObservation,
    blocker: &str,
    attacker: &str,
    pack: &CardPack,
) -> CombatBlockQuery {
    let lookup = |player, oracle| {
        let id = pack.id_for_oracle(oracle).unwrap();
        observation
            .battlefield
            .iter()
            .find(|card| {
                card.facts.controller == player && card.facts.identity == AnalysisIdentity::Card(id)
            })
            .unwrap()
            .handle
    };
    CombatBlockQuery {
        blocker: lookup(PlayerId(1), blocker),
        attacker: lookup(PlayerId(2), attacker),
    }
}

#[test]
fn analysis_pairwise_query_matches_live_production_rules() {
    let mut engine = engine(false);
    let mut objects = Vec::new();
    for player in [PlayerId(1), PlayerId(2)] {
        for oracle in [FOREST, BEARS, FLIER, SPIDER] {
            objects.push((player, oracle, battlefield(&mut engine, player, oracle)));
        }
    }
    let before = engine.state.canonical_hash();
    let observation = engine.observe_combat_for_analysis(PlayerId(1)).unwrap();
    let position =
        ObservedCombatPosition::import(engine.pack.clone(), observation.clone()).unwrap();
    for &(player, blocker, blocker_id) in &objects {
        if player != PlayerId(1) {
            continue;
        }
        for &(player, attacker, attacker_id) in &objects {
            if player != PlayerId(2) {
                continue;
            }
            let production = engine.is_current_creature(attacker_id)
                && engine.can_block(blocker_id, PlayerId(1))
                && engine.can_block_attacker(blocker_id, attacker_id);
            let actual = position.can_block(query(&observation, blocker, attacker, &engine.pack));
            assert_eq!(
                actual,
                CombatQueryResult::Exact(production),
                "{blocker} -> {attacker}"
            );
        }
    }
    assert_eq!(engine.state.canonical_hash(), before);
    assert_eq!(
        position.can_block(query(&observation, BEARS, FLIER, &engine.pack)),
        CombatQueryResult::Exact(false)
    );
    assert_eq!(
        position.can_block(query(&observation, SPIDER, FLIER, &engine.pack)),
        CombatQueryResult::Exact(true)
    );
}

#[test]
fn analysis_import_is_independent_and_status_queries_match() {
    let mut engine = engine(false);
    let blocker = battlefield(&mut engine, PlayerId(1), BEARS);
    let attacker = battlefield(&mut engine, PlayerId(2), BEARS);
    let observation = engine.observe_combat_for_analysis(PlayerId(1)).unwrap();
    let request = query(&observation, BEARS, BEARS, &engine.pack);
    let position = ObservedCombatPosition::import(engine.pack.clone(), observation).unwrap();
    for (tapped, phased_out) in [(true, false), (false, true), (false, false)] {
        let state = engine.state.objects_mut().get_mut(blocker).unwrap();
        let ObjectRole::Permanent(permanent) = &mut state.role else {
            panic!("permanent");
        };
        permanent.tapped = tapped;
        permanent.phased_out = phased_out;
        state.counters.insert(CounterKindId(1), GameInt::new(3));
        let observation = engine.observe_combat_for_analysis(PlayerId(1)).unwrap();
        let current =
            ObservedCombatPosition::import(engine.pack.clone(), observation.clone()).unwrap();
        let actual = current.can_block(query(&observation, BEARS, BEARS, &engine.pack));
        assert_eq!(
            actual,
            CombatQueryResult::Exact(
                engine.can_block(blocker, PlayerId(1))
                    && engine.can_block_attacker(blocker, attacker)
            )
        );
        assert_eq!(position.can_block(request), CombatQueryResult::Exact(true));
    }
}

#[test]
fn analysis_hidden_twins_have_identical_admission_facts_handles_and_queries() {
    let mut left = engine(false);
    let mut right = engine(true);
    let mut ids = Vec::new();
    for engine in [&mut left, &mut right] {
        for player in [PlayerId(1), PlayerId(2)] {
            for card in [FOREST, BEARS, FLIER, SPIDER] {
                ids.push(battlefield(engine, player, card));
            }
        }
    }
    assert_ne!(ids[..8], ids[8..]);
    right.state.revision = StateRevision(901);
    right.state.next_event = EventSeq(4567);
    let a = left.observe_combat_for_analysis(PlayerId(1)).unwrap();
    let b = right.observe_combat_for_analysis(PlayerId(1)).unwrap();
    assert_eq!(a, b);
    assert!(
        a.zones
            .iter()
            .flat_map(|zone| &zone.cards)
            .all(|card| matches!(card, AnalysisCardSlot::Unknown))
    );
    let request = query(&a, SPIDER, FLIER, &left.pack);
    let a = ObservedCombatPosition::import(left.pack.clone(), a).unwrap();
    let b = ObservedCombatPosition::import(right.pack.clone(), b).unwrap();
    assert_eq!(a.can_block(request), b.can_block(request));
}

#[test]
fn analysis_unknown_and_invalid_references_are_explicit() {
    let mut engine = engine(false);
    battlefield(&mut engine, PlayerId(1), BEARS);
    battlefield(&mut engine, PlayerId(2), BEARS);
    let mut observation = engine.observe_combat_for_analysis(PlayerId(1)).unwrap();
    let request = query(&observation, BEARS, BEARS, &engine.pack);
    observation
        .battlefield
        .iter_mut()
        .find(|card| card.handle == request.blocker)
        .unwrap()
        .facts
        .identity = AnalysisIdentity::Unknown;
    let position = ObservedCombatPosition::import(engine.pack.clone(), observation).unwrap();
    assert_eq!(
        position.can_block(request),
        CombatQueryResult::Indeterminate(CombatAnalysisReason::UnknownIdentity)
    );
    assert_eq!(
        position.can_block(CombatBlockQuery {
            blocker: AnalysisHandle(0),
            ..request
        }),
        CombatQueryResult::Indeterminate(CombatAnalysisReason::InvalidHandle)
    );
}
