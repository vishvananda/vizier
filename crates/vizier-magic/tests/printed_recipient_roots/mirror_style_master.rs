//! The trigger granted by Backup keeps the granting face's linked payload.
use crate::attacking_receipts::{
    A, B, attack, check_receipt, committed, power, reject_duplicates, resolve, resolve_delay,
    setup, unblocked,
};
use crate::common::{issued, pass, view_roundtrip_and_root};
use crate::knight::{object_in, root};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{MagicOutcome, Target};

const SOURCE: &str = include_str!("mirror_style_master.jsonl");
const MASTER: &str = "6a871d70-a46d-4357-8c7d-876f7a004eb7";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";

#[test]
fn backup_copies_modified_attackers_and_exiles_only_the_receipt() {
    let (mut game, mut id) = setup(SOURCE, MASTER, 6, &[(BEAR, 0), (MEMNITE, 1)]);
    committed(&pass(&mut game, &mut id));
    let outcome = pass(&mut game, &mut id);
    assert!(matches!(
        &outcome,
        MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
    ));
    view_roundtrip_and_root(&game, B, MASTER, "backup target");
    let mut granting = root(&game, A).expect("backup target authority");
    let bear = object_in(&granting, None, ZoneKind::Battlefield, BEAR);
    let decision = granting.pending_target_decision().unwrap();
    assert!(decision.choose_single(Target::Player(B)).is_none());
    let choice = decision.choose_single(Target::Object(bear)).unwrap();
    let mut next = granting.pending_command_id().unwrap().0;
    committed(&issued(&mut granting, &mut next, A, &choice));
    resolve(&mut granting, &mut next);
    assert_eq!(power(&granting, bear), 3);
    for viewer in [A, B] {
        let mut combat = root(&granting, viewer).unwrap();
        let mut serial = 1000;
        attack(&mut combat, &mut serial, &[BEAR, MEMNITE]);
        check_receipt(&combat, 0, &[1, 2]);
        reject_duplicates(&combat, viewer);
        let mut waiting = root(&combat, viewer).unwrap();
        check_receipt(&waiting, 0, &[1, 2]);
        let mut current = 2000;
        unblocked(&mut waiting, &mut current, 12);
        resolve_delay(&waiting, 0);
    }
}
