//! A single target spans the battlefield and face-up exile.
use crate::common::issued;
use crate::knight::{object_in, tap_mana};
use crate::target_predicate_helpers::{A, B, BEAR, ISLAND, MOUNTAIN, exercise, puzzle};
use vizier_magic_wire::state::ZoneKind::{Battlefield, Exile, Graveyard, Hand};
use vizier_magic_wire::{AbilityActivation, MagicCommand, MagicOutcome};

const SOURCE: &str = include_str!("vensers_diffusion.jsonl");
const DIFFUSION: &str = "048f4bb9-c5da-42d4-9af0-bd8754afce1a";
const BOLT: &str = "2b8afa9f-4236-4c02-a8d5-3c145caecfd6";

#[test]
fn permanent_branch_ignores_the_unsuspended_card() {
    let mut game = puzzle(
        SOURCE,
        &[
            (ISLAND, A, Battlefield),
            (ISLAND, A, Battlefield),
            (ISLAND, A, Battlefield),
            (DIFFUSION, A, Hand),
            (BEAR, B, Battlefield),
            (BOLT, B, Exile),
        ],
    );
    let mut id = 1;
    exercise(
        &mut game,
        &mut id,
        DIFFUSION,
        None,
        (Battlefield, BEAR),
        |after| {
            object_in(after, Some(A), Graveyard, DIFFUSION);
            object_in(after, Some(B), Hand, BEAR);
            object_in(after, None, Exile, BOLT);
        },
    );
}

#[test]
fn suspended_card_is_the_only_available_target() {
    let mut game = puzzle(
        SOURCE,
        &[
            (ISLAND, A, Battlefield),
            (ISLAND, A, Battlefield),
            (ISLAND, A, Battlefield),
            (MOUNTAIN, A, Battlefield),
            (DIFFUSION, A, Hand),
            (BOLT, A, Hand),
            (BEAR, B, Exile),
        ],
    );
    let mut id = 1;
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
    let pack = game.card_pack();
    let mechanic = pack
        .catalog()
        .registries
        .mechanics
        .id_for("casting.suspend")
        .unwrap();
    let ability = pack
        .abilities(pack.id_for_oracle(BOLT).unwrap())
        .into_iter()
        .find(|ability| ability.mechanic == mechanic)
        .unwrap();
    let activation = AbilityActivation {
        source: object_in(&game, Some(A), Hand, BOLT),
        ability_ordinal: ability.ordinal,
    };
    let taken = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::ActivateAbility { activation },
    );
    assert!(matches!(&taken, MagicOutcome::Committed(_)), "{taken:?}");
    exercise(
        &mut game,
        &mut id,
        DIFFUSION,
        None,
        (Exile, BOLT),
        |after| {
            object_in(after, Some(A), Graveyard, DIFFUSION);
            object_in(after, Some(A), Hand, BOLT);
            object_in(after, None, Exile, BEAR);
        },
    );
}
