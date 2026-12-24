use super::{
    MagicCommand, MagicEngine, MagicOutcome,
    test_support::{Driver, object_in},
};
use crate::{
    CardPack,
    state::{CastMethod, DashCost, ModeId, ObjectRole, StepKind, ZoneKind},
};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SUBJECT: &str = "00000000-0000-4000-8000-000000007109";
pub(super) const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007109","name":"Generic Dash Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature — Robot","oracle_text":"Flash\nDash {0}","power":"3","toughness":"3","keywords":["Flash","Dash"]}"#;

pub(super) fn cost_election_checkpoint_haste_and_delayed_return() {
    for dashed in [DashCost::Unpaid, DashCost::Paid] {
        let pack = CardPack::from_json_lines(SOURCE).unwrap();
        let card = pack.id_for_oracle(SUBJECT).unwrap();
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId(*b"dash-runtime-001"),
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
            panic!("dash cost election");
        };
        driver.checkpoint(&engine);
        driver.commit(
            &mut engine,
            A,
            decision
                .choose_modes(vec![ModeId(if dashed == DashCost::Paid { 2 } else { 1 })])
                .unwrap(),
        );
        let stack = engine.stack_objects()[0];
        let ObjectRole::Spell(spell) = &engine.state.active_object(stack).unwrap().role else {
            panic!("spell");
        };
        assert_eq!(spell.choices.dashed, dashed);
        assert_eq!(
            spell.cast_via,
            if dashed == DashCost::Paid {
                CastMethod::Alternative(super::dash::DASH_CAST)
            } else {
                CastMethod::Normal
            }
        );
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        let permanent = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
        let haste = engine
            .pack
            .catalog()
            .registries
            .keywords
            .id_for("Haste")
            .unwrap();
        assert_eq!(
            engine
                .current_characteristics(permanent)
                .unwrap()
                .keywords
                .contains(&haste),
            dashed == DashCost::Paid
        );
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
                    panic!("only one dash trigger")
                }
            }
        }
        assert_eq!(
            engine.stack_objects().len(),
            usize::from(dashed == DashCost::Paid)
        );
        assert!(engine.state.active_object(permanent).is_some());
        if dashed == DashCost::Paid {
            driver.checkpoint(&engine);
            driver.resolve(&mut engine);
            object_in(&engine, Some(A), ZoneKind::Hand, SUBJECT);
            assert!(engine.state.active_object(permanent).is_none());
        } else {
            assert!(engine.state.active_object(permanent).is_some());
        }
        driver.checkpoint(&engine);
    }
}
