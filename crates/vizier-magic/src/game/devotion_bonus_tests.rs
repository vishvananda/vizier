use super::devotion;
use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
use crate::state::{ManaKind, ZoneKind};
use crate::{CardPack, MagicEngine, ManaAbilityActivation, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BONUS: &str = "00000000-0000-4000-8000-00000000d1b3";
const BODY: &str = "00000000-0000-4000-8000-00000000d1b4";

// A Demigod with neither a God subtype nor legendary enchantment status
// isolates one disjunct. Its hybrid symbol also tests the combined mask.
fn fixture(owner: PlayerId) -> MagicEngine {
    let pack = CardPack::from_json_lines(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d1b3","name":"Generic Devotion Relic","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"Your devotion to each color and each combination of colors is increased by one.\n{T}: Add one mana of any color. If you control a God, a Demigod, or a legendary enchantment, you gain 1 life.","produced_mana":["B","G","R","U","W"]}
{"oracle_id":"00000000-0000-4000-8000-00000000d1b4","name":"Generic Hybrid Body","layout":"normal","mana_cost":"{W/U}","type_line":"Creature — Demigod","power":"1","toughness":"1","oracle_text":""}"#,
    )
    .unwrap();
    let cards = [(BONUS, A), (BONUS, A), (BONUS, B), (BODY, owner)]
        .into_iter()
        .map(|(oracle, owner)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([37; 16]),
        [37; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

#[test]
fn every_devotion_mask_counts_each_source_and_hybrid_symbol_once() {
    let game = fixture(A);
    let query = game.rules_query();
    for mask in 1..32 {
        let symbol = i64::from(mask & 3 != 0);
        assert_eq!(devotion(query, A, mask).unwrap(), 2 + symbol);
        assert_eq!(devotion(query, B, mask).unwrap(), 1);
    }
    assert!(devotion(query, A, 0).is_err());
    assert!(devotion(query, A, 32).is_err());
}

#[test]
fn a_demigod_alone_qualifies_only_for_its_controller() {
    for owner in [A, B] {
        let game = fixture(owner);
        let source = game.objects_in(game.location(ZoneKind::Battlefield, None))[0];
        let activation = ManaAbilityActivation {
            source,
            ability_ordinal: 1,
            mana_kind: Some(ManaKind::Green.into()),
            counters_removed: None,
            sacrifice: None,
        };
        let effects = game.mana_effects(activation, None).unwrap().unwrap();
        assert!(matches!(
            effects.first(),
            Some(ProgramEffect::CoreAction(CoreActionEffect::AddResource {
                player: A,
                kind: ManaKind::Green,
                amount: 1,
                ..
            }))
        ));
        if owner == A {
            assert!(matches!(
                &effects[1..],
                [ProgramEffect::LifeChange {
                    player: A,
                    amount: 1
                }]
            ));
        } else {
            assert_eq!(effects.len(), 1);
        }
    }
}

#[test]
fn characteristic_devotion_matches_queries_without_changing_raw_counts() {
    use vizier_content_magic::{CharacteristicCount, ManaColor};
    let game = fixture(A);
    let objects = game.objects_in(game.location(ZoneKind::Battlefield, None));
    let count = |source, selector| {
        crate::state::object_characteristic_count(
            &game.state,
            game.pack.catalog(),
            &game.characteristic_rules,
            source,
            selector,
        )
        .unwrap()
        .get()
    };
    for (source, player) in [(objects[0], A), (objects[2], B)] {
        for (mask, color) in [
            (1, ManaColor::White),
            (2, ManaColor::Blue),
            (4, ManaColor::Black),
            (8, ManaColor::Red),
            (16, ManaColor::Green),
        ] {
            let selector = CharacteristicCount::ControllerPermanentManaSymbols(color);
            assert_eq!(
                count(source, selector),
                devotion(game.rules_query(), player, mask).unwrap()
            );
        }
    }
    let body = objects[3];
    let own = CharacteristicCount::OwnManaSymbols(ManaColor::White);
    let grave = CharacteristicCount::ControllerGraveyardManaSymbols(ManaColor::White);
    let colorless = CharacteristicCount::ControllerPermanentManaSymbols(ManaColor::Colorless);
    assert_eq!(count(body, own), 1);
    assert_eq!(count(objects[0], own), 0);
    assert_eq!(count(body, grave), 0);
    assert_eq!(count(body, colorless), 0);
}
