//! Goad may be static and may come from someone other than the restriction's source.
use super::test_support::{BEARS, move_to_zone, setup_battlefield_with_aura};
use crate::state::{ObjectRole, ZoneKind, combat_participation_restrictions, goaders};
use vizier_content_magic::StaticRestriction;
use vizier_core::{MatchId, ObjectId, PlayerId};

const AURA: &str = "00000000-0000-4000-8000-000000004885";
const QUASIT: &str = "06cf7b77-ffd7-4192-903e-19bd06887ba1";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn check(game: &super::MagicEngine, target: ObjectId, restricted: bool) {
    let state = game.state();
    let catalog = game.card_pack().catalog();
    let rules = &game.characteristic_rules;
    let players = goaders(state, catalog, rules, target).unwrap();
    assert_eq!(players, [A].into_iter().collect());
    let restrictions = combat_participation_restrictions(state, catalog, rules, target).unwrap();
    assert_eq!(
        restrictions.contains(&StaticRestriction::CantBlock),
        restricted
    );
}

#[test]
fn static_goad_checks_current_controllers_and_survives_restriction_source_departure() {
    let aura = serde_json::json!({
        "oracle_id": AURA, "layout": "normal", "name": "Static Goad Witness",
        "type_line": "Enchantment — Aura", "mana_cost": "{R}",
        "oracle_text": "Enchant creature\nEnchanted creature gets +2/+2 and is goaded."
    });
    let source = include_str!("../../tests/printed_recipient_roots/bothersome_quasit.jsonl");
    let cards = format!("{source}{aura}");
    // A goads its own creature. Only B's restriction applies to it.
    let (mut game, _, _, first, second) = setup_battlefield_with_aura(
        MatchId([147; 16]),
        &cards,
        &[AURA, BEARS, QUASIT],
        &[QUASIT],
        (A, BEARS),
    );
    check(&game, first[1], true);
    move_to_zone(
        &mut game,
        second[0],
        ZoneKind::Graveyard,
        Some(B),
        ObjectRole::ZoneCard,
        1,
    );
    check(&game, first[1], false);
}
