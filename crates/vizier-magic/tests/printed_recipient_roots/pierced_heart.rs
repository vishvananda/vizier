use crate::knight;
use crate::recipient_choice::{A, B, MOUNTAIN, advance, cast, continue_both, with_walker};
use vizier_magic_wire::state::{StepKind, ZoneKind};

#[test]
fn upkeep_keeps_enchanted_player_after_aura_leaves() {
    const CURSE: &str = "f22c3624-6bd5-4761-b8ad-ac301ad9351c";
    const DISENCHANT: &str = "a7e97fa9-4b72-4548-b854-5be5f18a6f1a";
    const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
    let (mut game, mut id) = with_walker(
        include_str!("pierced_heart.jsonl"),
        &[
            (CURSE, B, ZoneKind::Hand),
            (DISENCHANT, A, ZoneKind::Hand),
            (PLAINS, A, ZoneKind::Battlefield),
            (PLAINS, A, ZoneKind::Battlefield),
        ],
    );
    advance(&mut game, &mut id, B, None);
    knight::tap_mana(&mut game, &mut id, B, MOUNTAIN, 2);
    cast(&mut game, &mut id, B, CURSE, Some(A));
    knight::resolve(&mut game, &mut id);
    advance(&mut game, &mut id, A, Some(StepKind::Upkeep));
    let aura = knight::object_in(&game, None, ZoneKind::Battlefield, CURSE);
    knight::tap_mana(&mut game, &mut id, A, PLAINS, 2);
    knight::cast_target(&mut game, &mut id, A, DISENCHANT, aura);
    knight::resolve(&mut game, &mut id);
    knight::object_in(&game, Some(B), ZoneKind::Graveyard, CURSE);
    continue_both(&mut game, &mut id, false);
}
