use super::*;

#[path = "execute_prepared_tests.rs"]
mod prepared;

const AMULET_OF_QUOZ: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/sets/ICE/amulet-of-quoz.mtg"
));
const JESTERS_MASK: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/sets/ICE/jester-s-mask.mtg"
));
const JESTERS_CAP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/sets/ICE/jester-s-cap.mtg"
));
#[test]
fn amulet_optional_ante_and_declined_coin_flip_execute_end_to_end() {
    let parsed = parse_input(AMULET_OF_QUOZ, "amulet-of-quoz.mtg").unwrap();
    let pack = compile_fixture_pack(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let executed = execute_fixture(fixture, &input).unwrap();
    let events = executed
        .fixture
        .engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .map(|event| &event.kind)
        .collect::<Vec<_>>();
    let flips = events
        .iter()
        .filter_map(|event| match event {
            vizier_magic::state::MagicEventKind::CalledCoinFlip(flip) => {
                Some(flip.random.draw.result)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    let losers = events
        .iter()
        .filter_map(|event| match event {
            vizier_magic::state::MagicEventKind::ParticipationChanged {
                player,
                after: vizier_magic::state::PlayerParticipation::Lost { .. },
                ..
            } => Some(*player),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(executed.report.category, CaseCategory::Legal);
    assert_eq!(flips, [1]);
    assert_eq!(losers, [vizier_core::PlayerId(2)]);
}

#[test]
fn jesters_mask_hand_exchange_executes_all_staged_choices() {
    let result = execute_source(JESTERS_MASK.as_bytes(), "jester-s-mask.mtg");
    assert_eq!(
        result.code,
        0,
        "{}",
        String::from_utf8_lossy(&result.output)
    );
}

#[test]
fn jesters_cap_target_library_search_executes_end_to_end() {
    prepared::assert_cleanup_fixture();
    let result = execute_source(JESTERS_CAP.as_bytes(), "jester-s-cap.mtg");
    assert_eq!(
        result.code,
        0,
        "{}",
        String::from_utf8_lossy(&result.output)
    );
}
