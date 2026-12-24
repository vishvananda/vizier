use super::{
    MagicCommand, MagicEngine, MagicOutcome,
    test_support::{Driver, object_in},
};
use crate::{
    CardPack,
    state::{BlitzCost, CastMethod, ModeId, ObjectRole, StepKind, ZoneKind},
};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SUBJECT: &str = "00000000-0000-4000-8000-000000007152";
pub(super) const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007152","name":"Generic Blitz Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature — Robot","oracle_text":"Flash\nBlitz {0}","power":"3","toughness":"3","keywords":["Flash","Blitz"]}"#;

pub(crate) fn cost_election_checkpoint_haste_sacrifice_and_death_draw() {
    for blitzed in [BlitzCost::Unpaid, BlitzCost::Paid] {
        let pack = CardPack::from_json_lines(SOURCE).unwrap();
        let card = pack.id_for_oracle(SUBJECT).unwrap();
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId(*b"blitz-runtime-01"),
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
            panic!("blitz cost election");
        };
        driver.checkpoint(&engine);
        driver.commit(
            &mut engine,
            A,
            decision
                .choose_modes(vec![ModeId(if blitzed == BlitzCost::Paid { 2 } else { 1 })])
                .unwrap(),
        );
        let stack = engine.stack_objects()[0];
        let ObjectRole::Spell(spell) = &engine.state.active_object(stack).unwrap().role else {
            panic!("spell");
        };
        assert_eq!(spell.choices.blitzed, blitzed);
        assert_eq!(
            spell.cast_via,
            if blitzed == BlitzCost::Paid {
                CastMethod::Alternative(super::blitz::BLITZ_CAST)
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
            blitzed == BlitzCost::Paid
        );
        let death = engine
            .pack
            .catalog()
            .registries
            .mechanics
            .id_for("internal.blitz_death")
            .unwrap();
        let grants = engine
            .current_characteristics(permanent)
            .unwrap()
            .abilities
            .iter()
            .filter(|id| engine.pack.catalog().ability(**id).unwrap().mechanic == death)
            .count();
        assert_eq!(grants, usize::from(blitzed == BlitzCost::Paid));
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
                    panic!("only one blitz trigger")
                }
            }
        }
        assert_eq!(
            engine.stack_objects().len(),
            usize::from(blitzed == BlitzCost::Paid)
        );
        assert!(engine.state.active_object(permanent).is_some());
        if blitzed == BlitzCost::Paid {
            driver.checkpoint(&engine);
            driver.pass_window(&mut engine);
            assert_eq!(engine.stack_objects().len(), 1, "death draw uses the stack");
            driver.checkpoint(&engine);
            driver.resolve(&mut engine);
            object_in(&engine, Some(A), ZoneKind::Graveyard, SUBJECT);

            assert!(engine.state.active_object(permanent).is_none());
        } else {
            assert!(engine.state.active_object(permanent).is_some());
        }
        driver.checkpoint(&engine);
    }
}

#[test]
fn concurrent_blitz_grants_expire_independently_and_spare_normal_casts() {
    let pack = CardPack::from_json_lines(SOURCE).unwrap();
    let card = pack.id_for_oracle(SUBJECT).unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"blitz-concurrent"),
        [42; 32],
        pack,
        [(A, vec![card; 20]), (B, vec![card; 20])],
        5,
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let mut permanents = Vec::new();
    for mode in [2, 2, 1] {
        let object = object_in(&engine, Some(A), ZoneKind::Hand, SUBJECT);
        let meta = driver.meta(&engine, A);
        let MagicOutcome::SuspendedModes(decision) =
            engine.submit(meta, MagicCommand::CastSpell { object })
        else {
            panic!("blitz election");
        };
        driver.commit(
            &mut engine,
            A,
            decision.choose_modes(vec![ModeId(mode)]).unwrap(),
        );
        driver.resolve(&mut engine);
        let battlefield = engine.location(ZoneKind::Battlefield, None);
        let permanent = engine
            .objects_in(battlefield)
            .iter()
            .copied()
            .find(|id| !permanents.contains(id))
            .unwrap();
        permanents.push(permanent);
    }
    let hand = engine.location(ZoneKind::Hand, Some(A));
    let before = engine.objects_in(hand).len();
    driver.checkpoint(&engine);
    driver.finish_turn(&mut engine);
    assert!(engine.state.active_object(permanents[0]).is_none());
    assert!(engine.state.active_object(permanents[1]).is_none());
    assert!(engine.state.active_object(permanents[2]).is_some());
    assert_eq!(
        engine.objects_in(hand).len(),
        before + 2,
        "one death draw per blitzed incarnation"
    );
    let graveyard = engine.location(ZoneKind::Graveyard, Some(A));
    assert_eq!(engine.objects_in(graveyard).len(), 2);
    driver.checkpoint(&engine);
    driver.finish_turn(&mut engine);
    assert!(engine.state.active_object(permanents[2]).is_some());
    assert_eq!(
        engine.objects_in(graveyard).len(),
        2,
        "expired schedules cannot sacrifice a normal cast"
    );
}
