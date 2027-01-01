use crate::seat_direction::{
    A, B, C, check, choose, committed, pay, resolve, root, start, to_attacks,
};
use crate::{common, knight};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, Target, state::ZoneKind,
};

const TEYO: &str = "0dfdf1a1-a3a9-490f-bd9d-dcba088c6785";

fn activate(game: &mut MagicEngine, id: &mut u64, ability_ordinal: u32) -> MagicOutcome {
    let source = knight::object_in(game, None, ZoneKind::Battlefield, TEYO);
    common::issued(
        game,
        id,
        A,
        &MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal,
            },
        },
    )
}

fn wall(game: &MagicEngine) {
    let flow = game.state().active_flow_context().unwrap();
    let registry = &game.card_pack().catalog().registries;
    let subtype = registry.subtypes.id_for("Wall").unwrap();
    let walls = flow
        .objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .map(|object| game.current_characteristics(*object).unwrap())
        .filter(|current| current.type_line.subtypes.contains(&subtype))
        .collect::<Vec<_>>();
    assert_eq!(walls.len(), 1);
    assert_eq!(walls[0].controller, Some(A));
    assert_eq!(walls[0].base_power_toughness(), (0, 4));
    let mut white = vizier_content_magic::ColorSet::default();
    white.insert(vizier_content_magic::ManaColor::White);
    assert_eq!(walls[0].colors, white);
    for keyword in ["Defender", "Flying"] {
        assert!(
            walls[0]
                .keywords
                .contains(&registry.keywords.id_for(keyword).unwrap())
        );
    }
}

#[test]
fn printed_teyo_keeps_the_same_direction_until_the_activators_next_turn() {
    let (mut game, mut id) = start(include_str!("teyo_geometric_tactician.jsonl"), TEYO);
    resolve(&mut game, &mut id);
    for player in game.players() {
        wall(&root(&game, player).unwrap());
    }
    let result = activate(&mut game, &mut id, 2);
    pay(&mut game, &mut id, result);
    choose(&mut game, &mut id, 1);
    to_attacks(&mut game, &mut id, A);
    check(&game, A, Some(C));
    to_attacks(&mut game, &mut id, B);
    check(&game, B, Some(A));
    to_attacks(&mut game, &mut id, C);
    check(&game, C, Some(B));
    to_attacks(&mut game, &mut id, A);
    // After expiry both opponents and B's planeswalker are legal.
    check(&game, A, None);
}

#[test]
fn printed_teyo_draws_only_for_controller_and_target_opponent() {
    let (mut game, mut id) = start(include_str!("teyo_geometric_tactician.jsonl"), TEYO);
    resolve(&mut game, &mut id);
    let hand = |game: &MagicEngine| {
        [A, B, C].map(|player| common::region(game, player, ZoneKind::Hand).len())
    };
    let [a, b, c] = hand(&game);
    let MagicOutcome::Suspended(target) = activate(&mut game, &mut id, 1) else {
        panic!("target opponent");
    };
    assert!(target.choose_single(Target::Player(A)).is_none());
    let command = target.choose_single(Target::Player(B)).unwrap();
    let outcome = common::issued(&mut game, &mut id, A, &command);
    pay(&mut game, &mut id, outcome);
    for _ in game.players() {
        committed(&common::pass(&mut game, &mut id));
    }
    for player in game.players() {
        let local = root(&game, player).unwrap();
        assert_eq!(hand(&local), [a + 1, b + 1, c]);
        wall(&local);
    }
}
