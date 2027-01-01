use super::*;
use vizier_magic_wire::state::ManaKind;

const SOURCE: &str = include_str!("zuko.jsonl");
const ORACLE: &str = "b5fd82b9-77de-4358-9ce7-915cc809a889";
const PHASE: PhaseKind = PhaseKind::PrecombatMain;

#[test]
fn first_main_life_loss_and_reentry_reset() {
    transfer(SOURCE, ORACLE, PHASE, 2, [18, 20], 16, [16, 18]);
}

#[test]
fn first_main_draw_costs_life_on_resolution() {
    draw(SOURCE, ORACLE, PHASE, 18);
}

#[test]
fn first_main_counter_and_mana_are_separate_choices() {
    let (mut game, mut id) = fixture(SOURCE, ORACLE);
    next_mode(&mut game, &mut id, A, PHASE);
    for number in [2, 3] {
        let mut copy = root(&game, A).unwrap();
        let mut local = 900;
        choose_mode(&mut copy, &mut local, number);
        assert_eq!(life(&copy, A), 20);
        resolve(&mut copy, &mut local);
        for viewer in [A, B] {
            let observed = root(&copy, viewer).unwrap();
            assert_eq!(life(&observed, A), 18);
            assert_eq!(life(&observed, B), 20);
            permanent(&observed, ORACLE, A, if number == 2 { 3 } else { 2 });
            let mana = &observed.state().active_instance().players[&A].mana;
            if number == 2 {
                assert!(mana.is_empty());
            } else {
                assert_eq!(mana.len(), 1);
                let unit = mana.iter().next().unwrap();
                assert_eq!(unit.kind, ManaKind::Red);
                assert_eq!(unit.amount.get(), 1);
            }
        }
    }
}
