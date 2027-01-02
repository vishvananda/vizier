//! Printed qualified-hexproof choices and colored-permanent guard in recipient roots.
use crate::common::{finish_payment, pass, submit, wire_pack};
use vizier_core::{Hash256, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard,
    PuzzleSetup, SemanticLocation, SemanticRegionHandle, SemanticRootHypothesis, SimulationError,
    Target, TargetSelection, ViewerProjection,
};

const SOURCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/game/testdata/printed-knight-hexproof-sources.jsonl"
));
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const SWORDS: &str = "b1544f21-7e98-461b-aed5-e748b0168c52";

#[derive(Clone, Copy)]
struct Case {
    knight: &'static str,
    guard: &'static str,
    matching_spell: &'static str,
    matching_land: &'static str,
    pump: i64,
}
const CASES: [Case; 2] = [
    Case {
        knight: "7b51a979-47e0-4b98-8ec5-8064c83422e1",
        guard: "3f79603a-3173-404e-8c69-b2254c1270dc",
        matching_spell: "058a8475-649f-433a-b258-42bc03bf40ba",
        matching_land: SWAMP,
        pump: 3,
    },
    Case {
        knight: "b89d912a-65a0-4bc9-9e1d-ff8317458a72",
        guard: "28a52ba1-95da-44e1-8ac5-0dc23c902394",
        matching_spell: "a167d593-cded-43e1-b9bb-2287dbd0cbec",
        matching_land: PLAINS,
        pump: 2,
    },
];

pub(crate) fn card_definition(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<vizier_core::CardDefId> {
    let flow = engine.state().active_flow_context().ok()?;
    flow.objects()
        .find(|(id, _)| *id == object)?
        .1
        .representation
        .card_like()
        .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
}

pub(crate) fn object_in(
    engine: &MagicEngine,
    player: Option<PlayerId>,
    zone: ZoneKind,
    oracle: &str,
) -> ObjectId {
    let definition = engine
        .card_pack()
        .id_for_oracle(oracle)
        .expect("definition");
    let flow = engine.state().active_flow_context().expect("active flow");
    flow.objects_in(flow.location(zone, player).expect("zone"))
        .expect("objects")
        .iter()
        .copied()
        .find(|object| card_definition(engine, *object) == Some(definition))
        .expect("object")
}

fn fixture(case: Case, guard_owner: PlayerId) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (case.knight, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
        (case.guard, guard_owner, ZoneKind::Battlefield),
        (SWORDS, A, ZoneKind::Hand),
        (case.matching_spell, A, ZoneKind::Hand),
        (case.matching_spell, B, ZoneKind::Hand),
        (PLAINS, A, ZoneKind::Battlefield),
        (case.matching_land, A, ZoneKind::Battlefield),
        (case.matching_land, A, ZoneKind::Battlefield),
        (case.matching_land, B, ZoneKind::Battlefield),
        (case.matching_land, B, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(id, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([64; 16]),
        [64; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while engine
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || engine
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (engine, id)
}

pub(crate) fn root(engine: &MagicEngine, viewer: PlayerId) -> Result<MagicEngine, SimulationError> {
    root_with_graph(engine, viewer, |_| {})
}

pub(crate) fn root_with_graph(
    engine: &MagicEngine,
    viewer: PlayerId,
    mutate: impl FnOnce(&mut vizier_magic_wire::SemanticReferenceGraph),
) -> Result<MagicEngine, SimulationError> {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
    let decoded = vizier_magic_wire::decode_player_view(&bytes, engine.card_pack()).unwrap();
    assert_eq!(decoded, view);
    let mut hypothesis = SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(viewer).unwrap(),
        ..engine
            .recipient_audit_successors(&projection, &decoded)
            .unwrap()
    };
    let flow = engine.state().active_flow_context().unwrap();
    for player in engine.players() {
        let definitions = |kind| {
            flow.objects_in(flow.location(kind, Some(player)).unwrap())
                .unwrap()
                .iter()
                .map(|object| card_definition(engine, *object).unwrap())
                .collect::<Vec<_>>()
        };
        let mut library = definitions(ZoneKind::Library);
        library.reverse();
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(player, definitions(ZoneKind::Hand));
    }
    let mut graph = decoded.recipient().graph().clone();
    mutate(&mut graph);
    MagicEngine::from_semantic_graph(
        MatchId([65; 16]),
        [65; 32],
        engine.card_pack().clone(),
        &graph,
        &hypothesis,
    )
}

fn power(engine: &MagicEngine, oracle: &str) -> i64 {
    let object = object_in(engine, None, ZoneKind::Battlefield, oracle);
    engine
        .current_characteristics(object)
        .unwrap()
        .power
        .unwrap()
        .get()
}

fn assert_roots_power(engine: &MagicEngine, case: Case, expected: i64) {
    assert_eq!(power(engine, case.knight), expected);
    for viewer in [A, B] {
        let copy = root(engine, viewer).expect("recipient root at ordinary priority");
        assert_eq!(power(&copy, case.knight), expected, "viewer {viewer:?}");
    }
}

#[track_caller]
pub(crate) fn tap_mana(
    engine: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    oracle: &str,
    sources: usize,
) {
    let definition = engine.card_pack().id_for_oracle(oracle).unwrap();
    for _ in 0..sources {
        let flow = engine.state().active_flow_context().unwrap();
        let source = flow
            .objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
            .unwrap()
            .iter()
            .copied()
            .find(|object| {
                card_definition(engine, *object) == Some(definition)
                    && flow.objects().any(|(id, state)| {
                        id == *object
                            && matches!(
                                &state.role, ObjectRole::Permanent(permanent)
                                    if permanent.base_controller == player && !permanent.tapped
                            )
                    })
            })
            .expect("untapped printed mana source");
        let outcome = submit(
            engine,
            id,
            player,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source,
                    ability_ordinal: 0,
                    mana_kind: None,
                    counters_removed: None,
                    sacrifice: None,
                },
            },
        );
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "printed mana {oracle}, source {source:?}, player {player:?}: {outcome:?}"
        );
    }
}

pub(crate) fn cast_target(
    engine: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    oracle: &str,
    target: ObjectId,
) {
    let source = object_in(engine, Some(player), ZoneKind::Hand, oracle);
    let MagicOutcome::Suspended(choice) = submit(
        engine,
        id,
        player,
        MagicCommand::CastSpell { object: source },
    ) else {
        panic!("expected target decision")
    };
    let outcome = submit(
        engine,
        id,
        player,
        choice.choose_single(Target::Object(target)).unwrap(),
    );
    finish_payment(engine, id, outcome);
}

pub(crate) fn resolve(engine: &mut MagicEngine, id: &mut u64) {
    for _ in 0..2 {
        assert!(matches!(pass(engine, id), MagicOutcome::Committed(_)));
    }
}

fn friendly_root_control(engine: &MagicEngine, case: Case) {
    let mut copy = root(engine, A).expect("owner root");
    let mut id = 1000;
    tap_mana(&mut copy, &mut id, A, case.matching_land, 2);
    let knight = object_in(&copy, None, ZoneKind::Battlefield, case.knight);
    cast_target(&mut copy, &mut id, A, case.matching_spell, knight);
    resolve(&mut copy, &mut id);
    assert_eq!(power(&copy, case.knight), 3 + case.pump);
}

fn opponent_target_choice(engine: &mut MagicEngine, id: &mut u64, case: Case) {
    assert!(matches!(pass(engine, id), MagicOutcome::Committed(_)));
    tap_mana(engine, id, B, case.matching_land, 2);
    let spell = object_in(engine, Some(B), ZoneKind::Hand, case.matching_spell);
    let MagicOutcome::Suspended(decision) =
        submit(engine, id, B, MagicCommand::CastSpell { object: spell })
    else {
        panic!("matching spell target choice")
    };
    let live_knight = object_in(engine, None, ZoneKind::Battlefield, case.knight);
    let live_bear = object_in(engine, None, ZoneKind::Battlefield, BEAR);
    assert!(
        decision
            .choose_single(Target::Object(live_knight))
            .is_none()
    );
    assert!(decision.choose_single(Target::Object(live_bear)).is_some());

    let mut copy = root(engine, B).expect("targeting recipient reconstructs pending choice");
    let knight = object_in(&copy, None, ZoneKind::Battlefield, case.knight);
    let bear = object_in(&copy, None, ZoneKind::Battlefield, BEAR);
    let pending = copy
        .pending_target_decision()
        .expect("recipient target decision");
    assert!(pending.choose_single(Target::Object(knight)).is_none());
    let mut rejected_copy = copy.clone();
    let before = rejected_copy.state().clone();
    let forged = MagicCommand::ChooseTargets {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        groups: vec![TargetSelection {
            group_id: pending.groups[0].id,
            targets: vec![Target::Object(knight)],
            divisions: Vec::new(),
        }],
    };
    let mut rejected_id = rejected_copy.pending_command_id().unwrap().0;
    assert!(matches!(
        submit(&mut rejected_copy, &mut rejected_id, B, forged),
        MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
    ));
    assert_eq!(
        rejected_copy.state(),
        &before,
        "illegal protected target must not change state"
    );
    let choice = pending
        .choose_single(Target::Object(bear))
        .expect("legal alternative");
    copy.player_view_action_for_command(&mut ViewerProjection::for_player_view(B, 7), B, &choice)
        .expect("recipient can bind legal alternative");
    let mut root_id = copy.pending_command_id().unwrap().0;
    let outcome = submit(&mut copy, &mut root_id, B, choice);
    finish_payment(&mut copy, &mut root_id, outcome);
    resolve(&mut copy, &mut root_id);
    assert_eq!(power(&copy, BEAR), 2 + case.pump);
    assert_eq!(power(&copy, case.knight), 2);

    // The nonacting viewer never acquires the opponent's target authority.
    match root(engine, A) {
        Ok(observer) => {
            if let Some(choice) = observer.pending_target_decision() {
                assert_ne!(choice.authority, A);
                let bear = object_in(&observer, None, ZoneKind::Battlefield, BEAR);
                let command = choice
                    .choose_single(Target::Object(bear))
                    .expect("legal alternative");
                assert!(
                    observer
                        .player_view_action_for_command(
                            &mut ViewerProjection::for_player_view(A, 7),
                            A,
                            &command,
                        )
                        .is_err()
                );
            }
        }
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("nonacting viewer root failed: {error:?}"),
    }
    let outcome = submit(
        engine,
        id,
        B,
        decision.choose_single(Target::Object(live_bear)).unwrap(),
    );
    finish_payment(engine, id, outcome);
    resolve(engine, id);
    assert_eq!(power(engine, BEAR), 2 + case.pump);
    assert_roots_power(engine, case, 2);
}

#[test]
fn printed_qualified_hexproof_and_any_player_guard_survive_recipient_roots() {
    for case in CASES {
        for owner in [A, B] {
            let (mut engine, mut id) = fixture(case, owner);
            assert_roots_power(&engine, case, 3);
            friendly_root_control(&engine, case);
            assert_eq!(
                power(&engine, case.knight),
                3,
                "independent branch is a no-op on live state"
            );
            tap_mana(&mut engine, &mut id, A, PLAINS, 1);
            let guard = object_in(&engine, None, ZoneKind::Battlefield, case.guard);
            cast_target(&mut engine, &mut id, A, SWORDS, guard);
            resolve(&mut engine, &mut id);
            // The green bear and colorless mana lands remain: neither matches the guard.
            assert_roots_power(&engine, case, 2);
            opponent_target_choice(&mut engine, &mut id, case);
        }
    }
}
