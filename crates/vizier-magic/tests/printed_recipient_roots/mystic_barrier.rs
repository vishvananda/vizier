use crate::seat_direction::{A, B, C, check, choose, start, to_attacks};

#[test]
fn printed_barrier_replaces_its_entry_choice_on_upkeep() {
    let (mut game, mut id) = start(
        include_str!("mystic_barrier.jsonl"),
        "0caf42f5-abff-48aa-9bbf-df6cba169ef3",
    );
    choose(&mut game, &mut id, 0);
    to_attacks(&mut game, &mut id, A);
    check(&game, A, Some(B));
    to_attacks(&mut game, &mut id, B);
    check(&game, B, Some(C));
    choose(&mut game, &mut id, 1);
    to_attacks(&mut game, &mut id, A);
    check(&game, A, Some(C));
}
