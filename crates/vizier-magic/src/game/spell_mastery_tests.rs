use super::*;
use crate::game::test_support::{BEARS, CARDS, move_to_zone, setup_battlefield};
use crate::state::{ObjectRole, ZoneKind};
use vizier_content_magic::CharacteristicCount;
use vizier_core::MatchId;

const INSTANT: &str = "00000000-0000-4000-8000-000000008901";
const SORCERY: &str = "00000000-0000-4000-8000-000000008902";
const BOTH: &str = "00000000-0000-4000-8000-000000008903";
const SOURCES: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000008901","name":"Generic Instant Seed","layout":"normal","type_line":"Instant","oracle_text":"You gain 1 life."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000008902","name":"Generic Sorcery Seed","layout":"normal","type_line":"Sorcery","oracle_text":"You gain 1 life."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000008903","name":"Generic Both Types Seed","layout":"normal","type_line":"Instant Sorcery","oracle_text":"You gain 1 life."}"#,
);

pub(in crate::game) fn mastery_count_uses_the_controller_graveyard_and_counts_each_card_once() {
    let (mut engine, _, _, own, enemy) = setup_battlefield(
        MatchId([89; 16]),
        &format!("{CARDS}\n{SOURCES}"),
        &[BEARS, INSTANT, SORCERY, BOTH, BEARS],
        &[INSTANT, SORCERY],
    );
    let source = own[0];
    let count = |engine: &MagicEngine| {
        crate::state::object_characteristic_count(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            source,
            CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards,
        )
        .unwrap()
        .get()
    };
    assert_eq!(count(&engine), 0);
    for (i, object) in enemy.into_iter().enumerate() {
        move_to_zone(
            &mut engine,
            object,
            ZoneKind::Graveyard,
            Some(PlayerId(2)),
            ObjectRole::ZoneCard,
            9 + i as u64,
        );
    }
    assert_eq!(count(&engine), 0);
    move_to_zone(
        &mut engine,
        own[4],
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        11,
    );
    assert_eq!(count(&engine), 0);
    for (i, object) in own[1..4].iter().enumerate() {
        move_to_zone(
            &mut engine,
            *object,
            ZoneKind::Graveyard,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            12 + i as u64,
        );
        assert_eq!(count(&engine), i64::try_from(i + 1).unwrap());
    }
    // A card with both qualifying types contributed once, not twice.
    assert_eq!(count(&engine), 3);
}
