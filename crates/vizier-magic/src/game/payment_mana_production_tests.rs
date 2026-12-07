use crate::state::{ObjectRole, ZoneKind};
use crate::{CardPack, MagicCommand, MagicEngine, ManaAbilityActivation, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

pub(in crate::game) fn zero_counted_mana_pays_tap_cost_without_producing_a_unit() {
    let oracle = "00000000-0000-4000-8000-000000004099";
    let source = serde_json::json!({"oracle_id": oracle, "name":"Generic Counted Mana Land", "layout":"normal", "type_line":"Land", "oracle_text":"{T}: Add {U} for each artifact you control."}).to_string();
    let pack = CardPack::from_json_lines(&source).unwrap();
    let definition = pack.id_for_oracle(oracle).unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([95; 16]),
        [4; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![PuzzleCard {
                definition,
                owner: PlayerId(1),
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    let source = engine
        .state()
        .objects()
        .iter()
        .find_map(|(id, object)| matches!(object.role, ObjectRole::Permanent(_)).then_some(id))
        .unwrap();
    let activation = ManaAbilityActivation {
        source,
        ability_ordinal: 0,
        mana_kind: None,
        sacrifice: None,
        counters_removed: None,
    };
    assert!(engine.mana_units(activation).unwrap().is_empty());
    assert!(
        engine
            .checked_mana_units_with_choices(activation, &crate::state::StackChoices::default())
            .unwrap()
            .is_empty()
    );
    let mut driver = crate::game::test_support::Driver::new();
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateManaAbility { activation },
    );
    let ObjectRole::Permanent(permanent) = &engine.state().objects().get(source).unwrap().role
    else {
        panic!("source");
    };
    assert!(permanent.tapped);
    let player = engine
        .state()
        .instances
        .get(engine.state().root_game)
        .unwrap()
        .players
        .get(&PlayerId(1))
        .unwrap();
    assert!(player.mana.is_empty());
}
