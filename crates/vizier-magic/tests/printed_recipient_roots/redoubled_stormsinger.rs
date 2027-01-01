//! Original Goblins never enter combat. Their copies survive until the end step.
use crate::attacking_receipts::{
    A, B, advance, attack, check_receipt, reject_duplicates, resolve, resolve_delay, setup, tokens,
    unblocked,
};
use crate::knight::root;
use vizier_magic_wire::state::{PhaseKind, StepKind};

const SOURCE: &str = include_str!("redoubled_stormsinger.jsonl");
const SINGER: &str = "792c4d38-41e6-49eb-bd4e-de0a5ac8330f";
const FODDER: &str = "d0d2c45b-b6e3-4999-bdab-976e8f0d6617";

#[test]
fn recent_tokens_are_copied_once_and_only_copies_are_sacrificed() {
    let (mut game, mut id) = setup(SOURCE, FODDER, 2, &[(SINGER, 0)]);
    resolve(&mut game, &mut id);
    assert_eq!(tokens(&game), (2, Vec::new()));
    for viewer in [A, B] {
        let mut combat = root(&game, viewer).expect("this-turn token entries");
        let mut serial = 1000;
        attack(&mut combat, &mut serial, &[SINGER]);
        check_receipt(&combat, 2, &[1, 1]);
        reject_duplicates(&combat, viewer);
        let mut waiting = root(&combat, viewer).unwrap();
        check_receipt(&waiting, 2, &[1, 1]);
        let mut current = 2000;
        unblocked(&mut waiting, &mut current, 15);
        assert_eq!(tokens(&waiting).1.len(), 2);
        assert_eq!(waiting.audit_delayed_trigger_effects().count(), 1);
        advance(&mut waiting, &mut current, PhaseKind::PostcombatMain, None);
        let mut after = root(&waiting, viewer).expect("postcombat copies");
        assert_eq!(tokens(&after).1.len(), 2);
        let mut last = 3000;
        advance(
            &mut after,
            &mut last,
            PhaseKind::Ending,
            Some(StepKind::End),
        );
        resolve_delay(&after, 2);
    }
}
