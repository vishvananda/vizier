//! The puzzle boards the node bench and the node-cost tests measure on: the
//! authored puzzles T21, T23, T25 and T26, the vanilla decks' standoff and
//! that standoff with a static source on it. One place, so a test asserts
//! counts on the board the bench prints them for.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use vizier_core::{MatchId, PlayerId};

use crate::state::ZoneKind;
use crate::{CardPack, HypotheticalPosition, MagicEngine, PuzzleCard, PuzzleSetup};

const CARDPACK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cardpacks/supported-playtest.vzc"
));

pub const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
pub const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
pub const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
pub const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
pub const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
pub const STRIP_MINE: &str = "d21a89eb-7c5b-459a-acc7-12b20b13bf79";
pub const DINGUS_EGG: &str = "1973f1e9-aa14-49dc-bafe-be17b30ba288";
pub const SINKHOLE: &str = "5a46ad2a-35b1-4dd5-b7c3-fec36b7c67ab";
pub const STONE_RAIN: &str = "6e880df6-fc00-43d2-a9c8-f575f40b78c6";
pub const ALI_BABA: &str = "ef3fdfea-330d-4948-94ec-67e344b48086";
pub const SCATHE_ZOMBIES: &str = "e0fefaf0-da20-4d58-8db7-019dba16c780";
pub const INVISIBILITY: &str = "de26b0c6-dfb7-45a8-9d7f-f8d45522d675";
pub const HOWL_FROM_BEYOND: &str = "403cf6ae-48a9-4ea9-894e-7135cfca4e1b";
pub const WALL_OF_BONE: &str = "8ffe4986-9e09-4421-ad26-296a4c0df9e4";
pub const WALL_OF_ICE: &str = "1945e165-7636-4727-89ba-3811251ef175";
pub const EARTH_ELEMENTAL: &str = "3c97c311-7ad5-47ec-b421-f6c3bfbda9fb";
pub const BASALT_MONOLITH: &str = "6b8cf2a0-b045-4d91-9d91-c602d40c6237";
pub const FIREBALL: &str = "aa7714b0-2bfb-458a-8ebf-37ec2c53383e";
pub const POWER_ARTIFACT: &str = "9a8c8d52-1701-4ae0-9d2d-cce4e476673b";
pub const WALL_OF_STONE: &str = "cd4cadb4-3156-49bd-b36e-12ba5c85938b";
pub const ICY_MANIPULATOR: &str = "3608f1f7-8dc5-4dd1-ae91-c830e1de9529";
/// Enters the puzzle with three +1/+1 counters, as the authored board says.
pub const TRISKELION: &str = "74f67dcf-5afb-45aa-8d4b-3cdb23f6f2a1";
pub const CRAW_WURM: &str = "6a462a69-3e42-41de-a3aa-a488d9f38d69";
pub const IRONROOT_TREEFOLK: &str = "b7c0bb85-fb87-4c73-bc1b-7b4dc763c7e8";
pub const SAVANNAH_LIONS: &str = "60ba93eb-39e6-4af2-9c66-cd38f72daff2";
pub const PEARLED_UNICORN: &str = "c071be90-0531-40cc-af46-0cbe80c4ddd4";
/// Attacks each combat if able: the printed attack requirement.
pub const JUGGERNAUT: &str = "4ac9116f-36bc-4d71-b696-d6ee064e1d58";
/// White creatures get +1/+1: a static source every derivation consults.
pub const CRUSADE: &str = "4692740f-be90-459f-8d90-c4ae71771595";
pub const GIANT_GROWTH: &str = "5748ebf1-24e3-499d-ab7c-c2cebd462a24";
pub const HOLY_STRENGTH: &str = "9357de36-f8be-4f49-b2c8-9fe9eaf82b07";

/// The boards by name.
pub const NAMES: [&str; 6] = ["t21", "t23", "t25", "t26", "wide", "lord"];

/// A board's cards, each with its owner and zone, and the life totals.
///
/// # Panics
///
/// Panics on a name outside [`NAMES`].
#[must_use]
pub fn board(name: &str) -> (Vec<(&'static str, u32, ZoneKind)>, [i64; 2]) {
    use ZoneKind::{Battlefield, Hand};
    match name {
        "t25" => (
            vec![
                (SWAMP, 1, Battlefield),
                (SWAMP, 1, Battlefield),
                (MOUNTAIN, 1, Battlefield),
                (MOUNTAIN, 1, Battlefield),
                (MOUNTAIN, 1, Battlefield),
                (STRIP_MINE, 1, Battlefield),
                (DINGUS_EGG, 1, Battlefield),
                (SINKHOLE, 1, Hand),
                (STONE_RAIN, 1, Hand),
                (FOREST, 2, Battlefield),
                (FOREST, 2, Battlefield),
                (FOREST, 2, Battlefield),
            ],
            [3, 6],
        ),
        "t26" => (
            vec![
                (SWAMP, 1, Battlefield),
                (SWAMP, 1, Battlefield),
                (SWAMP, 1, Battlefield),
                (SWAMP, 1, Battlefield),
                (MOUNTAIN, 1, Battlefield),
                (MOUNTAIN, 1, Battlefield),
                (ISLAND, 1, Battlefield),
                (ISLAND, 1, Battlefield),
                (ALI_BABA, 1, Battlefield),
                (SCATHE_ZOMBIES, 1, Battlefield),
                (INVISIBILITY, 1, Hand),
                (HOWL_FROM_BEYOND, 1, Hand),
                (SCATHE_ZOMBIES, 1, Hand),
                (WALL_OF_BONE, 2, Battlefield),
                (WALL_OF_ICE, 2, Battlefield),
                (EARTH_ELEMENTAL, 2, Battlefield),
            ],
            [20, 5],
        ),
        "t23" => (
            vec![
                (MOUNTAIN, 1, Battlefield),
                (ISLAND, 1, Battlefield),
                (ISLAND, 1, Battlefield),
                (BASALT_MONOLITH, 1, Battlefield),
                (FIREBALL, 1, Hand),
                (POWER_ARTIFACT, 1, Hand),
                (WALL_OF_STONE, 2, Battlefield),
            ],
            [20, 20],
        ),
        "t21" => (
            vec![
                (MOUNTAIN, 1, Battlefield),
                (ICY_MANIPULATOR, 1, Battlefield),
                (TRISKELION, 1, Battlefield),
                (WALL_OF_STONE, 2, Battlefield),
            ],
            [20, 7],
        ),
        // The vanilla decks' standoff: a dozen big creatures against
        // eighteen small ones, the board the browser opponent stalls on.
        "wide" => (wide(), [16, 8]),
        // The standoff with a Crusade on the white side: a static source
        // that every derivation on the board consults.
        "lord" => {
            let mut cards = wide();
            cards.push((CRUSADE, 2, Battlefield));
            (cards, [16, 8])
        }
        other => panic!("unknown board {other}; use one of {NAMES:?}"),
    }
}

fn wide() -> Vec<(&'static str, u32, ZoneKind)> {
    use ZoneKind::Battlefield;
    [
        vec![(FOREST, 1, Battlefield); 6],
        vec![(CRAW_WURM, 1, Battlefield); 6],
        vec![(IRONROOT_TREEFOLK, 1, Battlefield); 6],
        vec![(PLAINS, 2, Battlefield); 6],
        vec![(SAVANNAH_LIONS, 2, Battlefield); 10],
        vec![(PEARLED_UNICORN, 2, Battlefield); 8],
    ]
    .concat()
}

/// The card pack every board is built from.
///
/// # Panics
///
/// Panics when the published fixture cannot be admitted.
#[must_use]
pub fn pack() -> CardPack {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    PACK.get_or_init(|| CardPack::from_artifact(CARDPACK).expect("supported playtest cardpack"))
        .clone()
}

/// The puzzle setup of a board.
///
/// # Panics
///
/// Panics on an unknown board or a card the pack does not hold.
#[must_use]
pub fn setup(pack: &CardPack, name: &str) -> PuzzleSetup {
    let (cards, life) = board(name);
    PuzzleSetup {
        life,
        cards: cards
            .iter()
            .map(|(oracle, owner, zone)| PuzzleCard {
                definition: pack.id_for_oracle(oracle).expect("known card"),
                owner: PlayerId(*owner),
                zone: *zone,
                tapped: false,
                plus_one_counters: if *oracle == TRISKELION { 3 } else { 0 },
                attached_to: None,
            })
            .collect(),
    }
}

/// An engine at a board's start.
///
/// # Panics
///
/// Panics when the puzzle does not set up, as [`setup`] does.
#[must_use]
pub fn engine(pack: &CardPack, name: &str) -> MagicEngine {
    engine_for(pack, &setup(pack, name))
}

/// An engine at a setup's start, identified as every board is.
///
/// # Panics
///
/// Panics when the puzzle does not set up.
#[must_use]
pub fn engine_for(pack: &CardPack, setup: &PuzzleSetup) -> MagicEngine {
    MagicEngine::new_puzzle(MatchId([7; 16]), [8; 32], pack.clone(), setup).expect("puzzle")
}

/// A board's root position as the recipient search roots are: identical
/// lands pay as one class.
///
/// # Panics
///
/// Panics as [`engine`] does.
#[must_use]
pub fn position(pack: &CardPack, name: &str) -> HypotheticalPosition {
    let mut root = HypotheticalPosition::from_engine(engine(pack, name));
    root.certify_planning();
    root
}

/// Every board's root position, by name.
#[must_use]
pub fn positions(pack: &CardPack) -> BTreeMap<&'static str, HypotheticalPosition> {
    NAMES
        .into_iter()
        .map(|name| (name, position(pack, name)))
        .collect()
}
