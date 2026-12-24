//! Source counter costs commit before the activated ability resolves.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::{MagicEventKind, ObjectRole, ZoneKind};
use crate::{AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_content_magic::CounterKind;
use vizier_core::{MatchId, ObjectId, PlayerId};

const SOURCE: &str = "00000000-0000-4000-8000-00000000e901";
const DRAW: &str = "00000000-0000-4000-8000-00000000e902";
const PLAYER: PlayerId = PlayerId(1);

fn game(tapped: bool) -> (MagicEngine, Driver, ObjectId) {
    let source = serde_json::json!({"oracle_id":SOURCE,"name":"Counter Cost Probe","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{T}, Put a charge counter on this artifact: Draw a card.","keywords":[]});
    let draw = serde_json::json!({"oracle_id":DRAW,"name":"Counter Draw Probe","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":"","keywords":[]});
    let pack = node_fixture_pack(&format!("{source}\n{draw}"));
    let cards = [
        (SOURCE, ZoneKind::Battlefield, tapped),
        (DRAW, ZoneKind::Library, false),
    ]
    .into_iter()
    .map(|(id, zone, tapped)| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PLAYER,
        zone,
        tapped,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([0xe5; 16]),
        [0xe5; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
    (engine, driver, source)
}
fn activate(source: ObjectId) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    }
}
fn charge(engine: &MagicEngine, source: ObjectId) -> i64 {
    engine
        .state
        .objects()
        .get(source)
        .unwrap()
        .counters
        .get(&super::source_counter::kind_id(CounterKind::Charge))
        .map_or(0, |value| value.get())
}

#[test]
fn source_counter_cost_is_atomic_and_precedes_resolution() {
    let (mut blocked, mut driver, source) = game(true);
    let before = blocked.state().canonical_hash();
    let outcome = driver.submit(&mut blocked, PLAYER, activate(source), String::new());
    assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
    assert_eq!(blocked.state().canonical_hash(), before);
    assert_eq!(charge(&blocked, source), 0);
    assert_recipient_roots(&blocked);

    let (mut engine, mut driver, source) = game(false);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.commit(&mut engine, PLAYER, activate(source));
    assert_eq!(charge(&engine, source), 1);
    assert!(
        matches!(&engine.state.objects().get(source).unwrap().role, ObjectRole::Permanent(permanent) if permanent.tapped)
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PLAYER)))
            .is_empty()
    );
    assert_eq!(engine.batches().iter().flat_map(|batch| &batch.events).filter(|event| matches!(&event.kind, MagicEventKind::ObjectCounterChanged { object, .. } if *object == source)).count(), 1);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(charge(&engine, source), 1);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PLAYER)))
            .len(),
        1
    );
    assert_recipient_roots(&engine);
}
