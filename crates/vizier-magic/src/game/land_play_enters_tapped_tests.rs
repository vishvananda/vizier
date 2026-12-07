use super::*;
use crate::game::test_support::{Driver, engine_with_cardpack_and_opening, object_in};
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const TAPPED_LAND: &str = "00000000-0000-4000-8000-000000000901";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000901","name":"Tapped Test Land","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"This land enters tapped.\n{T}: Add {R}.","keywords":[],"produced_mana":["R"]}"#;

pub(super) fn assert_played_land_is_tapped() {
    let mut engine = engine_with_cardpack_and_opening(
        MatchId([9; 16]),
        crate::CardPack::from_json_lines(CARDS).expect("tapped land card pack"),
        &[TAPPED_LAND],
        &[TAPPED_LAND],
        1,
    );
    let player = PlayerId(1);
    let land = object_in(&engine, Some(player), ZoneKind::Hand, TAPPED_LAND);
    let mut driver = Driver::new();

    driver.commit(&mut engine, player, MagicCommand::PlayLand { object: land });

    let permanent = object_in(&engine, None, ZoneKind::Battlefield, TAPPED_LAND);
    let ObjectRole::Permanent(state) = &engine.state.objects().get(permanent).expect("land").role
    else {
        panic!("played land is not a permanent");
    };
    assert!(state.tapped);
}

#[test]
fn global_entry_rule_tracks_concurrent_source_incarnations() {
    use crate::game::test_support::{move_to_zone, setup_battlefield_with_pack};
    use crate::state::{DamageState, PermanentState, Timestamp};
    use vizier_core::CheckedI64;

    const RULE: &str = "00000000-0000-4000-8000-000000000902";
    crate::game::land_play_permission_tests::allowance_stacks_and_tracks_current_control_phasing_and_departure();
    assert_typed_dual_mana();
    super::dual_land_payment::one_dual_land_cannot_pay_two_colored_symbols();
    crate::game::entry_tapped_life::tests::entry_threshold_checks_each_current_player_at_the_boundary();
    let forest = include_str!("../../../../fixtures/cards/vertical-slice.jsonl")
        .lines()
        .find(|line| line.contains("\"name\":\"Forest\""))
        .expect("Forest source");
    let rule = r#"{"oracle_id":"00000000-0000-4000-8000-000000000902","name":"Generic Global Entry Rule","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"Permanents enter tapped.","keywords":[]}"#;
    let pack = crate::CardPack::from_json_lines(&format!("{forest}\n{rule}"))
        .expect("global entry rule cardpack");
    let (mut engine, _, _, sources, _) =
        setup_battlefield_with_pack(MatchId([10; 16]), pack, &[RULE, RULE], &[]);
    let player = PlayerId(1);
    let entering = object_in(&engine, None, ZoneKind::Battlefield, RULE);
    let applies = |engine: &MagicEngine| {
        engine
            .rules_query()
            .permanent_types_enter_tapped(entering, player, None)
            .expect("entry restriction query")
    };
    assert!(applies(&engine));
    move_to_zone(
        &mut engine,
        sources[0],
        ZoneKind::Graveyard,
        Some(player),
        ObjectRole::ZoneCard,
        1,
    );
    assert!(applies(&engine));
    move_to_zone(
        &mut engine,
        sources[1],
        ZoneKind::Graveyard,
        Some(player),
        ObjectRole::ZoneCard,
        2,
    );
    assert!(!applies(&engine));
    let old = sources[0];
    let card = object_in(&engine, Some(player), ZoneKind::Graveyard, RULE);
    let timestamp = engine.state.next_timestamp;
    move_to_zone(
        &mut engine,
        card,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: player,
            controlled_since: Timestamp(0),
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: CheckedI64::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        }),
        3,
    );
    let returned = object_in(&engine, None, ZoneKind::Battlefield, RULE);
    assert_ne!(returned, old);
    assert!(applies(&engine));
}

fn assert_typed_dual_mana() {
    use crate::game::test_support::{CARDS, FOREST, setup_battlefield_with_pack};
    use crate::state::ManaKind;

    for (subtypes, first, second) in [
        ("Mountain Plains", ManaKind::Red, ManaKind::White),
        ("Plains Island", ManaKind::White, ManaKind::Blue),
        ("Plains Swamp", ManaKind::White, ManaKind::Black),
        ("Swamp Forest", ManaKind::Black, ManaKind::Green),
        ("Swamp Mountain", ManaKind::Black, ManaKind::Red),
    ] {
        let land = format!(
            r#"{{"oracle_id":"{TAPPED_LAND}","name":"Generic Cycling Dual","layout":"normal","type_line":"Land — {subtypes}","oracle_text":"This land enters tapped.\nCycling {{2}}","keywords":["Cycling"]}}"#
        );
        let pack = crate::CardPack::from_json_lines(&format!("{CARDS}\n{land}"))
            .expect("typed dual cardpack");
        let (engine, _, _, sources, _) = setup_battlefield_with_pack(
            MatchId([11; 16]),
            pack,
            &[TAPPED_LAND, TAPPED_LAND, FOREST],
            &[],
        );
        for source in &sources[..2] {
            let abilities = engine.effective_mana_ability_definitions(*source);
            assert_eq!(abilities.len(), 2);
            assert!(abilities.iter().all(|ability| {
                ability
                    .activation
                    .as_ref()
                    .is_some_and(|activation| activation.taps_source && activation.is_mana_ability)
            }));
            let mut actual = engine
                .structurally_available_mana_abilities(PlayerId(1))
                .into_iter()
                .filter(|activation| activation.source == *source)
                .map(|activation| engine.mana_unit(activation).expect("fixed mana").kind)
                .collect::<Vec<_>>();
            actual.sort_unstable();
            let mut expected = [first, second];
            expected.sort_unstable();
            assert_eq!(actual, expected);
        }
        // Already compiled basic-land mana must not acquire a second copy.
        assert_eq!(
            engine.effective_mana_ability_definitions(sources[2]).len(),
            1
        );
    }
}
