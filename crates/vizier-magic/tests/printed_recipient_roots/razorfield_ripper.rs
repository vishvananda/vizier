//! CR 702.151. Both payments feed the same two reconfigure actions.
use crate::common::{issued, issued_payment, view_roundtrip_and_root};
use crate::keyword_payments::{A, B, BEAR, ISLAND, attack, committed, puzzle, unblocked};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_magic_state::counter_kind::ENERGY_COUNTER;
use vizier_magic_wire::state::{ObjectRole, ZoneKind};
use vizier_magic_wire::{AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, Target};

const SOURCE: &str = include_str!("razorfield_ripper.jsonl");
const RIPPER: &str = "ef842299-8a31-4793-9142-2bcd7a8b2fab";
const THEORIST: &str = "b07ef53e-46db-457e-a5a2-846bb9805b70";
const MANA_ATTACH: u32 = 1;
const MANA_DETACH: u32 = 2;
const ENERGY_ATTACH: u32 = 3;
const ENERGY_DETACH: u32 = 4;

fn energy(game: &MagicEngine) -> i64 {
    game.state()
        .active_instance()
        .players
        .get(&A)
        .unwrap()
        .counters
        .get(&ENERGY_COUNTER)
        .map_or(0, |count| count.get())
}

fn tapped_lands(game: &MagicEngine) -> usize {
    let definition = game.card_pack().id_for_oracle(ISLAND).unwrap();
    game.state()
        .active_flow_context()
        .unwrap()
        .objects()
        .filter(|(_, row)| {
            matches!(&row.role, ObjectRole::Permanent(state) if state.tapped)
                && row
                    .representation
                    .card_like()
                    .is_some_and(|card| card.card_definition() == Some(definition))
        })
        .count()
}

fn creature(game: &MagicEngine) -> bool {
    let object = object_in(game, None, ZoneKind::Battlefield, RIPPER);
    let catalog = game.card_pack().catalog();
    let kind = catalog.registries.card_types.id_for("Creature").unwrap();
    game.current_characteristics(object)
        .unwrap()
        .type_line
        .card_types
        .contains(&kind)
}

fn check_body(game: &MagicEngine, attacker: &str, size: i64) {
    let object = object_in(game, None, ZoneKind::Battlefield, attacker);
    let body = game.current_characteristics(object).unwrap();
    assert_eq!(body.power.unwrap().get(), size);
    assert_eq!(body.toughness.unwrap().get(), size);
}

fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "reconfigure", stage);
    }
}

fn finish(game: &mut MagicEngine, id: &mut u64, outcome: &MagicOutcome) {
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        views(game, "mana");
        let command = game.pending_command_id().unwrap();
        committed(&issued_payment(game, payment, command));
        *id = command.0 + 1;
    } else {
        committed(outcome);
    }
    views(game, "on stack");
    resolve(game, id);
    views(game, "resolved");
}

fn setup() -> MagicEngine {
    let mut rows = vec![
        (RIPPER, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
        (THEORIST, A, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 4));
    let (mut game, mut id) = puzzle(SOURCE, &rows);
    views(&game, "initial");
    let object = object_in(&game, Some(A), ZoneKind::Hand, THEORIST);
    let casting = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    finish(&mut game, &mut id, &casting);
    resolve(&mut game, &mut id);
    assert_eq!(energy(&game), 3);
    assert_eq!(tapped_lands(&game), 2);
    game
}

fn activate(game: &mut MagicEngine, id: &mut u64, ordinal: u32) {
    let source = object_in(game, None, ZoneKind::Battlefield, RIPPER);
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: ordinal,
        },
    };
    let mut result = issued(game, id, A, &command);
    let attaching = matches!(ordinal, MANA_ATTACH | ENERGY_ATTACH);
    if attaching {
        let MagicOutcome::Suspended(decision) = &result else {
            panic!("expected an attachment target");
        };
        views(game, "host");
        let host = object_in(game, None, ZoneKind::Battlefield, BEAR);
        let choice = decision.choose_single(Target::Object(host)).unwrap();
        result = issued(game, id, A, &choice);
    }
    finish(game, id, &result);
    assert_ne!(creature(game), attaching);
}

fn combat(game: &mut MagicEngine, id: &mut u64, attacker: &str, size: i64) {
    let before = energy(game);
    attack(game, id, attacker);
    assert_eq!(energy(game), before);
    for viewer in [A, B] {
        assert!(
            root_with_graph(game, viewer, |graph| {
                let stacked = graph.stack.last_mut().unwrap();
                stacked
                    .references
                    .triggered
                    .as_mut()
                    .unwrap()
                    .captures
                    .clear();
            })
            .is_err()
        );
        let mut copy = root(game, viewer).expect("attack trigger");
        let mut next = 400;
        resolve(&mut copy, &mut next);
        assert_eq!(energy(&copy), before + 1);
        check_body(&copy, attacker, size);
    }
    resolve(game, id);
    views(game, "snapshot");
    assert_eq!(energy(game), before + 1);
    check_body(game, attacker, size);
    unblocked(game, id);
    assert_eq!(
        game.state()
            .active_instance()
            .players
            .get(&B)
            .unwrap()
            .life
            .get(),
        20 - size
    );
}

#[test]
fn mana_attach_then_energy_detach_preserves_the_equipped_attack_snapshot() {
    let game = setup();
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut id = 100;
        activate(&mut copy, &mut id, MANA_ATTACH);
        assert_eq!(tapped_lands(&copy), 4);
        assert_eq!(energy(&copy), 3);
        combat(&mut copy, &mut id, BEAR, 6);
        activate(&mut copy, &mut id, ENERGY_DETACH);
        assert_eq!(energy(&copy), 1);
        check_body(&copy, BEAR, 6);
        check_body(&copy, RIPPER, 3);
    }
}

#[test]
fn energy_attach_then_mana_detach_restores_the_creature_attack() {
    let game = setup();
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut id = 100;
        activate(&mut copy, &mut id, ENERGY_ATTACH);
        assert_eq!(energy(&copy), 0);
        assert_eq!(tapped_lands(&copy), 2);
        activate(&mut copy, &mut id, MANA_DETACH);
        assert_eq!(tapped_lands(&copy), 4);
        combat(&mut copy, &mut id, RIPPER, 4);
        check_body(&copy, BEAR, 2);
    }
}
