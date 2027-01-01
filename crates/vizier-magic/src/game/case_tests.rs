use super::plan;
use crate::game::test_support::{CARDS, FOREST, setup_battlefield};
use crate::state::{Duration, MagicEventKind, ObjectRole, SOLVED_DESIGNATION, TargetRef, ZoneKind};
use vizier_core::{MatchId, PlayerId};
const CASE: &str = "00000000-0000-4000-8000-000000007193";
fn source() -> String {
    serde_json::json!({"oracle_id":CASE,"name":"Generic Library Case","layout":"case","type_line":"Enchantment — Case", "oracle_text":"You may play an additional land on each of your turns.\nTo solve — You control seven or more lands.\nSolved — You may look at the top card of your library any time, and you may play lands and cast creature and enchantment spells from the top of your library.","keywords":["Solved"]}).to_string()
}
pub(crate) fn solving_checks_the_threshold_and_gates_library_access() {
    for count in [6, 7] {
        let mut cards = vec![CASE];
        // The common battlefield helper supplies two Forests for each player.
        cards.extend(std::iter::repeat_n(FOREST, count - 2));
        let (mut engine, _, mut driver, objects, _) = setup_battlefield(
            MatchId([71; 16]),
            &format!("{CARDS}\n{}", source()),
            &cards,
            &[],
        );
        let subject = objects[0];
        let lands = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .filter(|object| {
                engine.controller(**object) == Some(PlayerId(1))
                    && engine
                        .card_definition(**object)
                        .is_some_and(|id| engine.pack.is_land(id))
            })
            .count();
        assert_eq!(lands, count);
        assert!(!crate::game::library_top_permission::can_look(
            &engine,
            PlayerId(1)
        ));
        driver.enter_attack_declaration(&mut engine);
        driver.commit(
            &mut engine,
            PlayerId(1),
            crate::MagicCommand::DeclareAttackers {
                attackers: vec![],
                attacker_defenders: vec![],
                defender: PlayerId(2),
                bands: vec![],
            },
        );
        while engine.active_flow().turn.step != Some(crate::state::StepKind::End) {
            match engine.active_flow().priority {
                crate::state::PriorityState::Window { .. } => driver.pass_window(&mut engine),
                crate::state::PriorityState::Unavailable => {
                    driver.commit(
                        &mut engine,
                        PlayerId(2),
                        crate::MagicCommand::DeclareBlockers { blocks: vec![] },
                    );
                }
                crate::state::PriorityState::TriggerPlacement { .. } => panic!("one solve trigger"),
            }
        }
        if count == 7 {
            driver.resolve(&mut engine);
        } else {
            assert!(
                engine.stack_objects().is_empty(),
                "a subthreshold Case must not trigger"
            );
        }
        let solved = engine
            .state
            .active_object(subject)
            .unwrap()
            .designations
            .iter()
            .any(|d| d.kind == SOLVED_DESIGNATION);
        assert_eq!(solved, count == 7);
        assert_eq!(
            crate::game::library_top_permission::can_look(&engine, PlayerId(1)),
            count == 7
        );
        assert!(!crate::game::library_top_permission::can_look(
            &engine,
            PlayerId(2)
        ));
        driver.checkpoint(&engine);
        if count == 7 {
            let ObjectRole::Permanent(permanent) =
                &mut engine.state.objects_mut().get_mut(subject).unwrap().role
            else {
                panic!("Case permanent");
            };
            permanent.base_controller = PlayerId(2);
            assert!(!crate::game::library_top_permission::can_look(
                &engine,
                PlayerId(1)
            ));
            assert!(crate::game::library_top_permission::can_look(
                &engine,
                PlayerId(2)
            ));
            crate::game::test_support::move_to_zone(
                &mut engine,
                subject,
                ZoneKind::Hand,
                Some(PlayerId(1)),
                ObjectRole::ZoneCard,
                9719,
            );
            let returned = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
            assert!(
                engine
                    .state
                    .active_object(returned)
                    .unwrap()
                    .designations
                    .is_empty()
            );
            assert!(!crate::game::library_top_permission::can_look(
                &engine,
                PlayerId(2)
            ));
        }
    }
}
pub(crate) fn solving_is_idempotent_and_preserves_other_designations() {
    let (engine, _, _, objects, _) = setup_battlefield(
        MatchId([72; 16]),
        &format!("{CARDS}\n{}", source()),
        &[CASE],
        &[],
    );
    let target = TargetRef::Object(objects[0]);
    let mut mutations = vec![];
    plan((&engine).into(), &target, &mut mutations).unwrap();
    plan((&engine).into(), &target, &mut mutations).unwrap();
    assert_eq!(mutations.len(), 1);
    let MagicEventKind::ObjectDesignationsChanged { before, after, .. } = &mutations[0] else {
        panic!("designation mutation");
    };
    assert!(before.is_empty());
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].kind, SOLVED_DESIGNATION);
    assert_eq!(after[0].duration, Duration::Permanent);
}
