use super::{
    MagicCommand, MagicEngine, MagicOutcome,
    test_support::{Driver, object_in},
};
use crate::{
    CardPack,
    state::{CastMethod, ModeId, ObjectRole, StepKind, WarpCost, ZoneKind},
};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SUBJECT: &str = "00000000-0000-4000-8000-000000007185";
pub(super) const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007185","name":"Generic Warp Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature — Robot","oracle_text":"Flash\nWarp {0}","power":"3","toughness":"3","keywords":["Flash","Warp"]}"#;

pub(super) fn cost_election_checkpoint_delayed_exile_and_later_normal_cast() {
    for warped in [WarpCost::Unpaid, WarpCost::Paid] {
        let pack = CardPack::from_json_lines(SOURCE).unwrap();
        let card = pack.id_for_oracle(SUBJECT).unwrap();
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId(*b"warp-runtime-001"),
            [41; 32],
            pack,
            [(A, vec![card; 20]), (B, vec![card; 20])],
            2,
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let object = object_in(&engine, Some(A), ZoneKind::Hand, SUBJECT);
        let meta = driver.meta(&engine, A);
        let MagicOutcome::SuspendedModes(decision) =
            engine.submit(meta, MagicCommand::CastSpell { object })
        else {
            panic!("warp cost election");
        };
        driver.checkpoint(&engine);
        driver.commit(
            &mut engine,
            A,
            decision
                .choose_modes(vec![ModeId(if warped == WarpCost::Paid { 2 } else { 1 })])
                .unwrap(),
        );
        let stack = engine.stack_objects()[0];
        let ObjectRole::Spell(spell) = &engine.state.active_object(stack).unwrap().role else {
            panic!("spell");
        };
        assert_eq!(spell.choices.warped, warped);
        assert_eq!(
            spell.cast_via,
            if warped == WarpCost::Paid {
                CastMethod::Alternative(super::warp::WARP_CAST)
            } else {
                CastMethod::Normal
            }
        );
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        let permanent = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
        driver.checkpoint(&engine);
        driver.enter_attack_declaration(&mut engine);
        driver.commit(
            &mut engine,
            A,
            MagicCommand::DeclareAttackers {
                attacker_defenders: Vec::new(),
                attackers: Vec::new(),
                defender: B,
                bands: Vec::new(),
            },
        );
        while engine.active_flow().turn.step != Some(StepKind::End) {
            match engine.active_flow().priority {
                crate::state::PriorityState::Window { .. } => driver.pass_window(&mut engine),
                crate::state::PriorityState::Unavailable => driver.commit(
                    &mut engine,
                    B,
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ),
                crate::state::PriorityState::TriggerPlacement { .. } => {
                    panic!("only one warp trigger")
                }
            }
        }
        assert_eq!(
            engine.stack_objects().len(),
            usize::from(warped == WarpCost::Paid)
        );
        assert!(engine.state.active_object(permanent).is_some());
        if warped == WarpCost::Paid {
            driver.checkpoint(&engine);
            driver.resolve(&mut engine);
            let exiled = object_in(&engine, None, ZoneKind::Exile, SUBJECT);
            assert!(!super::warp::can_cast_exiled(&engine, exiled, A));
            driver.checkpoint(&engine);
            driver.finish_turn(&mut engine);
            assert!(super::warp::can_cast_exiled(&engine, exiled, A));
            assert!(!super::warp::can_cast_exiled(&engine, exiled, B));
            driver.enter_main(&mut engine);
            driver.finish_turn(&mut engine);
            driver.enter_main(&mut engine);
            driver.commit(&mut engine, A, MagicCommand::CastSpell { object: exiled });
            let stack = engine.stack_objects()[0];
            let ObjectRole::Spell(spell) = &engine.state.active_object(stack).unwrap().role else {
                panic!("spell");
            };
            assert_eq!(spell.cast_via, CastMethod::Normal);
            assert_eq!(spell.choices.warped, WarpCost::Unpaid);
            driver.resolve(&mut engine);
            driver.finish_turn(&mut engine);
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Battlefield, None))
                    .len(),
                1
            );
        } else {
            assert!(
                engine
                    .objects_in(engine.location(ZoneKind::Exile, None))
                    .is_empty()
            );
        }
    }
}

pub(super) fn exile_permission_is_limited_to_its_first_exile_incarnation() {
    concurrent_warp_permissions_follow_each_exact_incarnation();
    let pack = CardPack::from_json_lines(SOURCE).unwrap();
    let card = pack.id_for_oracle(SUBJECT).unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"warp-runtime-002"),
        [43; 32],
        pack,
        [(A, vec![card; 20]), (B, vec![card; 20])],
        2,
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let object = object_in(&engine, Some(A), ZoneKind::Hand, SUBJECT);
    let meta = driver.meta(&engine, A);
    let MagicOutcome::SuspendedModes(decision) =
        engine.submit(meta, MagicCommand::CastSpell { object })
    else {
        panic!("warp cost election");
    };
    driver.commit(
        &mut engine,
        A,
        decision.choose_modes(vec![ModeId(2)]).unwrap(),
    );
    driver.resolve(&mut engine);
    driver.finish_turn(&mut engine);
    let exiled = object_in(&engine, None, ZoneKind::Exile, SUBJECT);
    assert!(super::warp::can_cast_exiled(&engine, exiled, A));
    super::test_support::move_to_zone(
        &mut engine,
        exiled,
        ZoneKind::Graveyard,
        Some(A),
        ObjectRole::ZoneCard,
        100,
    );
    let graveyard = object_in(&engine, Some(A), ZoneKind::Graveyard, SUBJECT);
    super::test_support::move_to_zone(
        &mut engine,
        graveyard,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        101,
    );
    let reexiled = object_in(&engine, None, ZoneKind::Exile, SUBJECT);
    assert_ne!(reexiled, exiled);
    assert!(!super::warp::can_cast_exiled(&engine, reexiled, A));
    assert!(!super::exile_play_permission::allows(&engine, A, reexiled));
    driver.checkpoint(&engine);
}

fn concurrent_warp_permissions_follow_each_exact_incarnation() {
    let pack = CardPack::from_json_lines(SOURCE).unwrap();
    let card = pack.id_for_oracle(SUBJECT).unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"warp-runtime-003"),
        [47; 32],
        pack,
        [(A, vec![card; 20]), (B, vec![card; 20])],
        2,
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    for _ in 0..2 {
        let object = object_in(&engine, Some(A), ZoneKind::Hand, SUBJECT);
        let meta = driver.meta(&engine, A);
        let MagicOutcome::SuspendedModes(decision) =
            engine.submit(meta, MagicCommand::CastSpell { object })
        else {
            panic!("warp election");
        };
        driver.commit(
            &mut engine,
            A,
            decision.choose_modes(vec![ModeId(2)]).unwrap(),
        );
        driver.resolve(&mut engine);
    }
    driver.finish_turn(&mut engine);
    let exiled = engine
        .objects_in(engine.location(ZoneKind::Exile, None))
        .to_vec();
    assert_eq!(exiled.len(), 2);
    for object in &exiled {
        assert!(super::warp::can_cast_exiled(&engine, *object, A));
        assert!(!super::warp::can_cast_exiled(&engine, *object, B));
    }
    super::test_support::move_to_zone(
        &mut engine,
        exiled[0],
        ZoneKind::Hand,
        Some(A),
        ObjectRole::ZoneCard,
        100,
    );
    assert!(!super::warp::can_cast_exiled(&engine, exiled[0], A));
    assert!(super::warp::can_cast_exiled(&engine, exiled[1], A));
    driver.checkpoint(&engine);
}
