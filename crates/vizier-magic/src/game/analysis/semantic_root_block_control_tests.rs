//! Block-control effects and their public unblocked-attacker observations.
use super::{projected_view, truth, try_projected_view_with_projection};
use crate::game::analysis::hypothetical::{decision_actor, projected_decision_actor};
use crate::game::analysis::simulation_actions::Context;
use crate::game::test_support::Driver;
use crate::state::ZoneKind;
use crate::{
    BlockAssignment, CardPack, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup,
    SemanticTriggerCapture, ViewerProjection, VisibleActionKind,
};
use std::sync::OnceLock;
use vizier_core::{MatchId, ObjectId, PlayerId};

const ATTACKER: PlayerId = PlayerId(1);
const DEFENDER: PlayerId = PlayerId(2);

fn declaration(controlled: bool, twin: bool) -> (MagicEngine, Driver, Vec<ObjectId>) {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            let source = std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-block-control.jsonl"
            ))
            .unwrap();
            CardPack::from_json_lines(&source).unwrap()
        })
        .clone();
    let hidden = if twin { "Island" } else { "Forest" };
    let mut rows = vec![
        ("Melee", ATTACKER, ZoneKind::Hand),
        ("Mountain", ATTACKER, ZoneKind::Battlefield),
        ("Grizzly Bears", ATTACKER, ZoneKind::Battlefield),
        ("Grizzly Bears", ATTACKER, ZoneKind::Battlefield),
        ("Grizzly Bears", DEFENDER, ZoneKind::Battlefield),
        ("Grizzly Bears", DEFENDER, ZoneKind::Battlefield),
        (hidden, DEFENDER, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n(
        ("Forest", ATTACKER, ZoneKind::Battlefield),
        4,
    ));
    for player in [ATTACKER, DEFENDER] {
        rows.extend(std::iter::repeat_n((hidden, player, ZoneKind::Library), 6));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([245; 16]),
        [246; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: rows
                .into_iter()
                .map(|(name, owner, zone)| PuzzleCard {
                    definition: pack.id_for_name(name).unwrap(),
                    owner,
                    zone,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap();
    let attackers = engine
        .creatures()
        .into_iter()
        .filter(|object| engine.controller(*object) == Some(ATTACKER))
        .collect::<Vec<_>>();
    let mut driver = Driver::new();
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        ATTACKER,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: attackers.clone(),
            defender: DEFENDER,
            bands: Vec::new(),
        },
    );
    if controlled {
        let activations = engine.available_mana_abilities(ATTACKER);
        for activation in activations {
            driver.commit(
                &mut engine,
                ATTACKER,
                MagicCommand::ActivateManaAbility { activation },
            );
        }
        let melee = engine
            .objects_in(engine.location(ZoneKind::Hand, Some(ATTACKER)))
            .iter()
            .copied()
            .find(|object| engine.card_definition(*object) == pack.id_for_name("Melee"))
            .unwrap();
        driver.commit(
            &mut engine,
            ATTACKER,
            MagicCommand::CastSpell { object: melee },
        );
        driver.pass_window(&mut engine);
    }
    driver.pass_window(&mut engine);
    (engine, driver, attackers)
}

#[test]
fn blocker_control_names_the_production_actor_and_rejects_the_defender() {
    for controlled in [false, true] {
        let (engine, _, attackers) = declaration(controlled, false);
        let actor = if controlled { ATTACKER } else { DEFENDER };
        assert_eq!(decision_actor(&engine), actor);
        assert_eq!(projected_decision_actor(&engine), actor);
        let blocker = engine
            .creatures()
            .into_iter()
            .find(|object| engine.controller(*object) == Some(DEFENDER))
            .unwrap();
        let command = MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker,
                attacker: attackers[0],
            }],
        };
        for viewer in [ATTACKER, DEFENDER] {
            let mut projection = ViewerProjection::for_player_view(viewer, 7);
            let view =
                try_projected_view_with_projection(&engine, viewer, &mut projection).unwrap();
            let offered = view
                .view()
                .actions
                .iter()
                .any(|offer| offer.kind == VisibleActionKind::DeclareBlockers);
            assert_eq!(offered, viewer == actor);
            assert_eq!(
                engine
                    .player_view_action_for_command(&mut projection, viewer, &command)
                    .is_ok(),
                viewer == actor
            );
        }
    }
}

#[test]
fn unblocked_attacker_capture_rebuilds_roots_and_checkpoint_futures() {
    let (mut native, mut driver, attackers) = declaration(true, false);
    let blockers = native
        .creatures()
        .into_iter()
        .filter(|object| native.controller(*object) == Some(DEFENDER))
        .collect::<Vec<_>>();
    driver.checkpoint(&native);
    driver.commit(
        &mut native,
        ATTACKER,
        MagicCommand::DeclareBlockers {
            blocks: blockers
                .into_iter()
                .map(|blocker| BlockAssignment {
                    blocker,
                    attacker: attackers[0],
                })
                .collect(),
        },
    );
    let graph = projected_view(&native, ATTACKER)
        .recipient()
        .graph()
        .clone();
    assert_eq!(graph.stack.len(), 1);
    let triggered = graph.stack[0].references.triggered.as_ref().unwrap();
    assert!(matches!(
        triggered.captures.as_slice(),
        [SemanticTriggerCapture::Object(_)]
    ));
    let definition = native.pack.catalog().ability(triggered.definition).unwrap();
    let captured =
        crate::state::TypedValue::Object(crate::state::ObjectReference::Live(attackers[1]));
    assert!(crate::game::trigger_capture_schema::valid(
        definition,
        native.pack.catalog(),
        std::slice::from_ref(&captured)
    ));
    for captures in [
        Vec::new(),
        vec![crate::state::TypedValue::Integer(1.into())],
        vec![captured, crate::state::TypedValue::Integer(0.into())],
    ] {
        assert!(!crate::game::trigger_capture_schema::valid(
            definition,
            native.pack.catalog(),
            &captures
        ));
    }
    let (mut root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([247; 16]),
        [248; 32],
        native.pack.clone(),
        &graph,
        &truth(&native, &graph),
    )
    .unwrap();
    let (context, _) = Context::semantic_seed(&root, &bindings, ATTACKER).unwrap();
    assert_eq!(super::super::export(&root, &context).unwrap(), graph);
    let mut rebuilt_driver = Driver::new();
    rebuilt_driver.next_command = 1000;
    for (engine, driver) in [(&mut native, &mut driver), (&mut root, &mut rebuilt_driver)] {
        driver.checkpoint(engine);
        driver.pass_window(engine);
        driver.checkpoint(engine);
        assert!(engine.stack_objects().is_empty());
        let combat = engine.active_flow().combat.as_ref().unwrap();
        assert_eq!(combat.attackers.len(), 1);
        assert_eq!(combat.blockers.len(), 2);
        let untapped = engine
            .creatures()
            .into_iter()
            .filter(|object| engine.controller(*object) == Some(ATTACKER))
            .filter(|object| {
                matches!(
                    engine.state.objects().get(*object).map(|row| &row.role),
                    Some(crate::state::ObjectRole::Permanent(permanent)) if !permanent.tapped
                )
            })
            .count();
        assert_eq!(untapped, 1);
    }
    assert_eq!(
        native.semantic_reference_graph(ATTACKER).unwrap(),
        root.semantic_reference_graph(ATTACKER).unwrap()
    );
}

#[test]
fn blocker_control_keeps_opponent_hands_and_libraries_private() {
    let (first, _, _) = declaration(true, false);
    let (second, _, _) = declaration(true, true);
    assert_eq!(
        projected_view(&first, ATTACKER),
        projected_view(&second, ATTACKER)
    );
}
