//! An event that starts no resolution records nothing, however many there are.
use super::ability_resolutions::record;
use super::{MINUS_ONE_MINUS_ONE_COUNTER, MagicEngine};
use crate::state::{MagicEventKind, ZoneKind};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_content_magic::counts_own_resolutions;
use vizier_core::{CheckedI64, MatchId, PlayerId};

const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000006400","name":"Generic Resolution Counter","layout":"normal","type_line":"Creature","power":"2","toughness":"2","oracle_text":"Whenever another creature you control enters, you gain 1 life. If this is the second time this ability has resolved this turn, draw a card.","keywords":[]}"#;

/// Rule 608.2h: the record is made only as a resolution starts.
#[test]
fn a_thousand_unrelated_events_record_no_resolution() {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let watcher = pack.id_for_name("Generic Resolution Counter").unwrap();
    let engine = MagicEngine::new_puzzle(
        MatchId([65; 16]),
        [65; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![PuzzleCard {
                definition: watcher,
                owner: PlayerId(1),
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    assert!(engine.pack.tracks_ability_resolutions());
    let creature = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    for count in 0..1_000 {
        let event = MagicEventKind::ObjectCounterChanged {
            object: creature,
            kind: MINUS_ONE_MINUS_ONE_COUNTER,
            before: CheckedI64::new(count),
            after: CheckedI64::new(count + 1),
            by: None,
        };
        assert_eq!(
            record(
                &engine.state,
                &engine.pack,
                &engine.characteristic_rules,
                &event
            )
            .unwrap(),
            None
        );
    }
}

/// Two orders of abilities that count nothing reach one position, so only an
/// ability with a reader of its own count is recorded.
#[test]
fn only_an_ability_that_counts_its_resolutions_is_recorded() {
    const PLAIN: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000006401","name":"Generic Plain Watcher","layout":"normal","type_line":"Creature","power":"2","toughness":"2","oracle_text":"Whenever another creature you control enters, you gain 1 life.","keywords":[]}"#;
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{PLAIN}")).unwrap();
    assert!(pack.tracks_ability_resolutions());
    let counts = |name: &str| {
        let card = pack.id_for_name(name).unwrap();
        let catalog = pack.catalog();
        let face = catalog.face(catalog.card(card).unwrap().faces[0]).unwrap();
        face.abilities
            .iter()
            .any(|id| counts_own_resolutions(catalog, catalog.ability(*id).unwrap()))
    };
    assert!(counts("Generic Resolution Counter"));
    assert!(!counts("Generic Plain Watcher"));
}
