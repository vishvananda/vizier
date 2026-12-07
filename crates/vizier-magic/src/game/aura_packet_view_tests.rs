//! Paired wire views, issued choices, independent roots and checkpoint replay for Aura composition.
use super::hand_discard_player_view_tests::{pass, view_roundtrip_and_root, wire_pack};
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire as wire;
use wire::state::{ObjectRole, ZoneKind};
use wire::{MagicCommand, MagicEngine, MagicOutcome, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn paired(engine: &MagicEngine, stage: &str) {
    let checkpoint = wire::encode_checkpoint_bytes(engine);
    let restored = wire::decode_checkpoint_bytes(&checkpoint, engine.card_pack().clone()).unwrap();
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(engine, viewer, "attached Aura composition", stage);
    }
}

fn issued(engine: &mut MagicEngine, id: &mut u64, command: &MagicCommand) -> MagicOutcome {
    let mut projection = wire::ViewerProjection::for_player_view(A, 7);
    let action = engine
        .player_view_action_for_command(&mut projection, A, command)
        .unwrap_or_else(|error| panic!("issued {command:?}: {error:?}"));
    let (meta, command) = engine
        .player_view_dispatch(&mut projection, &action, ActorId(101), ClientCommandId(*id))
        .unwrap();
    let outcome = engine.submit(meta, command);
    if matches!(outcome, MagicOutcome::Committed(_)) {
        *id += 1;
    }
    outcome
}

fn object(engine: &MagicEngine, name: &str) -> ObjectId {
    let definition = engine.card_pack().id_for_name(name).unwrap();
    engine
        .state()
        .active_objects()
        .find_map(|(id, object)| {
            (object.representation.card_like()?.card_definition()? == definition).then_some(id)
        })
        .unwrap()
}

fn board(text: &str, host_type: &str, tapped: bool) -> MagicEngine {
    let source = [
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000092021", "name":"Generic Wire Aura", "layout":"normal", "mana_cost":"{1}", "type_line":"Enchantment — Aura", "oracle_text":text}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000092022", "name":"Generic Wire Host", "layout":"normal", "type_line":host_type, "power":"2", "toughness":"3", "oracle_text":"{T}: Add {C}."}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000092023", "name":"Generic Wire Untap", "layout":"normal", "mana_cost":"{0}", "type_line":"Instant", "oracle_text":"Untap target artifact."}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000092024", "name":"Generic Wire Destruction", "layout":"normal", "mana_cost":"{0}", "type_line":"Instant", "oracle_text":"Destroy target enchantment."}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000092025", "name":"Generic Wire Land Destruction", "layout":"normal", "mana_cost":"{0}", "type_line":"Instant", "oracle_text":"Destroy target land."}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000092026", "name":"Generic Wire Mana", "layout":"normal", "type_line":"Land", "oracle_text":"{T}: Add {C}."}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000092027", "name":"Generic Wire Fodder", "layout":"normal", "type_line":"Creature", "power":"1", "toughness":"1", "oracle_text":""}),
    ].into_iter().map(|row| row.to_string()).collect::<Vec<_>>().join("\n");
    let pack = wire_pack(&source);
    let cards = [
        ("Generic Wire Aura", A, ZoneKind::Hand),
        ("Generic Wire Untap", A, ZoneKind::Hand),
        ("Generic Wire Destruction", A, ZoneKind::Hand),
        ("Generic Wire Land Destruction", A, ZoneKind::Hand),
        ("Generic Wire Host", B, ZoneKind::Battlefield),
        ("Generic Wire Mana", A, ZoneKind::Battlefield),
        ("Generic Wire Fodder", A, ZoneKind::Battlefield),
        ("Generic Wire Mana", A, ZoneKind::Library),
        ("Generic Wire Mana", B, ZoneKind::Library),
    ]
    .into_iter()
    .map(|(name, owner, zone)| wire::PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: name == "Generic Wire Host" && tapped,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    MagicEngine::new_puzzle(
        MatchId([211; 16]),
        [211; 32],
        pack,
        &wire::PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn cast(engine: &mut MagicEngine, id: &mut u64, name: &str, target: ObjectId) {
    let object = object(engine, name);
    let MagicOutcome::Suspended(choice) = issued(engine, id, &MagicCommand::CastSpell { object })
    else {
        panic!("target choice");
    };
    paired(engine, "targets");
    let outcome = issued(
        engine,
        id,
        &choice.choose_single(Target::Object(target)).unwrap(),
    );
    if let MagicOutcome::SuspendedPayment(_) = outcome {
        paired(engine, "payment");
        recipient_pay(engine, id);
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    paired(engine, "stack");
}

fn recipient_pay(engine: &mut MagicEngine, id: &mut u64) {
    use wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: A,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = wire::ViewerProjection::for_player_view(A, 7);
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(wire::SemanticLocation {
                region: wire::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let decks = std::collections::BTreeMap::from([
        (
            A,
            [
                "Generic Wire Aura",
                "Generic Wire Untap",
                "Generic Wire Destruction",
                "Generic Wire Land Destruction",
                "Generic Wire Mana",
                "Generic Wire Mana",
                "Generic Wire Fodder",
            ]
            .into_iter()
            .map(|name| engine.card_pack().id_for_name(name).unwrap())
            .collect(),
        ),
        (
            B,
            vec![
                engine.card_pack().id_for_name("Generic Wire Host").unwrap(),
                engine.card_pack().id_for_name("Generic Wire Mana").unwrap(),
            ],
        ),
    ]);
    let prepared = wire::prepare_recipient_interactions(
        engine.card_pack(),
        &view.recipient().search_request(&decks, &[], 1, [211; 32]),
        view.view(),
        wire::PaymentPlanningLimits {
            outcome_scope: wire::PaymentOutcomeScope::CostBoundary,
            ..Default::default()
        },
    )
    .unwrap();
    let report = prepared
        .payments
        .into_iter()
        .next()
        .unwrap()
        .report
        .unwrap();
    assert!(!report.truncated);
    for action in report.plan.unwrap().decision.steps {
        let (meta, command) = engine
            .player_view_dispatch(&mut projection, &action, ActorId(101), ClientCommandId(*id))
            .unwrap();
        assert!(matches!(
            engine.submit(meta, command),
            MagicOutcome::Committed(_)
        ));
        *id += 1;
    }
}

fn resolve(engine: &mut MagicEngine, id: &mut u64) {
    let before = engine.project(A).stack.len();
    for _ in 0..4 {
        assert!(matches!(pass(engine, id), MagicOutcome::Committed(_)));
        if engine.project(A).stack.len() != before {
            return;
        }
    }
    panic!("resolution did not advance");
}

pub(super) fn assert_contract() {
    casting_only_target_state();
    conditional_entry_after_source_leaves();
    animated_land_death_capture();
    mandatory_upkeep_choice();
}

fn casting_only_target_state() {
    let text = "Enchant permanent\nYou can't choose an untapped permanent as this spell's target as you cast it.\nYou control enchanted permanent.";
    let mut engine = board(text, "Artifact", true);
    let mut id = 1;
    paired(&engine, "initial");
    let host = object(&engine, "Generic Wire Host");
    cast(&mut engine, &mut id, "Generic Wire Aura", host);
    cast(&mut engine, &mut id, "Generic Wire Untap", host);
    resolve(&mut engine, &mut id);
    resolve(&mut engine, &mut id);
    paired(&engine, "untapped attachment");
    let aura = object(&engine, "Generic Wire Aura");
    assert!(
        engine
            .state()
            .active_objects()
            .any(|(id, object)| id == aura && matches!(object.role, ObjectRole::Permanent(_)))
    );
}

fn conditional_entry_after_source_leaves() {
    let text = "Enchant permanent\nWhen this Aura enters, if enchanted permanent is tapped, untap it.\nYou control enchanted permanent.";
    for tapped in [false, true] {
        let mut engine = board(text, "Artifact", tapped);
        let mut id = 1;
        paired(&engine, "initial entry");
        let host = object(&engine, "Generic Wire Host");
        cast(&mut engine, &mut id, "Generic Wire Aura", host);
        // Resolving the Aura replaces it with its trigger when the condition holds.
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
        paired(&engine, "entry condition");
        assert_eq!(engine.project(A).stack.len(), usize::from(tapped));
        if tapped {
            let aura = object(&engine, "Generic Wire Aura");
            cast(&mut engine, &mut id, "Generic Wire Destruction", aura);
            resolve(&mut engine, &mut id);
            paired(&engine, "departed Aura");
            resolve(&mut engine, &mut id);
        }
        paired(&engine, "resolved entry");
        assert!(engine.state().active_objects().any(|(id, object)| id == host && matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.tapped)));
    }
}

fn animated_land_death_capture() {
    let text = "Enchant land\nEnchanted land is a 2/2 blue Elemental creature with flying. It's still a land.\nWhen enchanted land dies, return that card to its owner's hand.";
    let mut engine = board(text, "Land — Forest", false);
    let mut id = 1;
    paired(&engine, "initial animation");
    let host = object(&engine, "Generic Wire Host");
    cast(&mut engine, &mut id, "Generic Wire Aura", host);
    resolve(&mut engine, &mut id);
    paired(&engine, "animated land");
    cast(&mut engine, &mut id, "Generic Wire Land Destruction", host);
    // The dying land and its Aura each acquire new incarnations before return resolves.
    assert!(matches!(
        pass(&mut engine, &mut id),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut engine, &mut id),
        MagicOutcome::Committed(_)
    ));
    paired(&engine, "captured graveyard successor");
    resolve(&mut engine, &mut id);
    paired(&engine, "returned owner hand");
    assert!(engine.project(A).stack.is_empty());
}

fn mandatory_upkeep_choice() {
    let text = "Enchant creature\nAt the beginning of your upkeep, sacrifice a creature.\nEnchanted creature gets +3/+3 and has trample.\nEnchanted creature is a Demon Spirit.";
    let mut engine = board(text, "Creature", false);
    let mut id = 1;
    paired(&engine, "initial upkeep Aura");
    let host = object(&engine, "Generic Wire Host");
    let fodder = object(&engine, "Generic Wire Fodder");
    cast(&mut engine, &mut id, "Generic Wire Aura", host);
    resolve(&mut engine, &mut id);
    paired(&engine, "upkeep Aura attached");
    for _ in 0..80 {
        if let Some(choice) = engine.pending_object_choice_decision() {
            paired(&engine, "mandatory sacrifice");
            assert_eq!(choice.candidates, [fodder]);
            assert!(choice.choose(host).is_none());
            assert!(matches!(
                issued(&mut engine, &mut id, &choice.choose(fodder).unwrap()),
                MagicOutcome::Committed(_)
            ));
            paired(&engine, "sacrifice resolved");
            return;
        }
        let view = engine.project(A);
        let outcome = if view.priority.holder.is_some() {
            pass(&mut engine, &mut id)
        } else {
            let active = view.turn.active_player.unwrap();
            let defender = if active == A { B } else { A };
            let command = match view.turn.step {
                Some(wire::state::StepKind::DeclareAttackers) => MagicCommand::DeclareAttackers {
                    attackers: Vec::new(),
                    defender,
                    attacker_defenders: Vec::new(),
                    bands: Vec::new(),
                },
                Some(wire::state::StepKind::DeclareBlockers) => {
                    MagicCommand::DeclareBlockers { blocks: Vec::new() }
                }
                step => panic!("unexpected combat boundary {step:?}"),
            };
            let chooser = if matches!(command, MagicCommand::DeclareBlockers { .. }) {
                defender
            } else {
                active
            };
            super::hand_discard_player_view_tests::submit(&mut engine, &mut id, chooser, command)
        };
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "{outcome:?}"
        );
    }
    panic!("upkeep did not request a sacrifice");
}
