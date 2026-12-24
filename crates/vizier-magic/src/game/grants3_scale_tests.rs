//! A count of the event's cards is one captured value of one trigger, however
//! many cards the event moves (rules 603.2c and 608.2c).
use super::{CardPack, MagicEngine, MatchId, ZoneKind, object_in};
use crate::game::test_support::{Driver, crowded_engine};

const BROOD: &str = "00000000-0000-4000-8000-000000006331";
const WISP: &str = "00000000-0000-4000-8000-000000006332";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000006331","name":"Generic Brood","layout":"normal","type_line":"Creature","power":"1","toughness":"1","oracle_text":"Whenever one or more creature cards are put into your graveyard from anywhere, put that many +1/+1 counters on this creature.","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000006332","name":"Generic Wisp","layout":"normal","type_line":"Creature","power":"0","toughness":"0","oracle_text":"","keywords":[]}"#,
);

#[test]
fn a_thousand_cards_that_leave_at_once_make_one_trigger_with_their_count() {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let group = |oracle, count| {
        let definition = pack.id_for_oracle(oracle).unwrap();
        (definition, ZoneKind::Battlefield, count)
    };
    let groups = [group(BROOD, 1), group(WISP, 1_000)];
    let mut engine: MagicEngine = crowded_engine(MatchId([68; 16]), pack, &groups);
    let brood = object_in(&engine, None, ZoneKind::Battlefield, BROOD);
    let mut driver = Driver::new();
    driver.next_command = 970_000;
    // The state-based action moves every wisp at once (rule 704.5f).
    driver.pass_holder(&mut engine);
    let stack = engine.location(ZoneKind::Stack, None);
    assert_eq!(engine.objects_in(stack).len(), 1);
    driver.resolve(&mut engine);
    let counters = engine.state.objects().get(brood).unwrap().counters
        [&crate::game::PLUS_ONE_PLUS_ONE_COUNTER]
        .get();
    assert_eq!(counters, 1_000);
}
