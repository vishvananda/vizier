use super::*;
use crate::game::test_support::{Driver, engine_with_cardpack_and_opening, play_land};

const DUAL_LAND: &str = "00000000-0000-4000-8000-000000000941";
const TWO_COLOR_SPELL: &str = "00000000-0000-4000-8000-000000000942";

pub(super) fn one_dual_land_cannot_pay_two_colored_symbols() {
    let dual_land = format!(
        r#"{{"oracle_id":"{DUAL_LAND}","name":"Generic Snow Dual","layout":"normal","type_line":"Snow Land — Mountain Plains","oracle_text":"({{T}}: Add {{R}} or {{W}}.)","keywords":[],"produced_mana":["R","W"]}}"#
    );
    let two_color_spell = format!(
        r#"{{"oracle_id":"{TWO_COLOR_SPELL}","name":"Generic Red White Spell","layout":"normal","mana_cost":"{{R}}{{W}}","type_line":"Instant","oracle_text":"You gain 1 life.","keywords":[],"produced_mana":null}}"#
    );
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{dual_land}\n{two_color_spell}"))
        .expect("dual land payment pack");
    let player = PlayerId(1);
    let mut engine = engine_with_cardpack_and_opening(
        MatchId([94; 16]),
        pack,
        &[DUAL_LAND, TWO_COLOR_SPELL],
        &[DUAL_LAND, TWO_COLOR_SPELL],
        2,
    );
    let spell = object_in(&engine, Some(player), ZoneKind::Hand, TWO_COLOR_SPELL);
    let mut driver = Driver::new();
    play_land(&mut engine, &mut driver, player, DUAL_LAND);
    let land = object_in(&engine, None, ZoneKind::Battlefield, DUAL_LAND);

    let mut colors = engine
        .structurally_available_mana_abilities(player)
        .into_iter()
        .filter(|activation| activation.source == land)
        .map(|activation| engine.mana_unit(activation).expect("intrinsic mana").kind)
        .collect::<Vec<_>>();
    colors.sort_unstable();
    let mut expected = [ManaKind::Red, ManaKind::White];
    expected.sort_unstable();
    assert_eq!(colors, expected);

    let cast = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object: spell },
        "cast red-white spell".to_owned(),
    );
    assert!(
        matches!(cast, MagicOutcome::Rejected(CommandRejection::CannotPay)),
        "one permanent cannot pay both colored symbols: {cast:?}"
    );
    assert!(matches!(
        engine.state.objects().get(land).map(|state| &state.role),
        Some(ObjectRole::Permanent(permanent)) if !permanent.tapped
    ));
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(player)))
            .contains(&spell)
    );
}
