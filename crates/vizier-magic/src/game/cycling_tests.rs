use super::test_support::{Driver, object_in};
use super::{CardPack, MagicCommand, MagicEngine, MatchId, PlayerId};
use crate::AbilityActivation;
use crate::state::{DiscardCause, MagicEventKind, ZoneKind, ZoneMoveReason};

pub(super) const CYCLER: &str = "00000000-0000-4000-8000-00000000c029";
pub(super) const FILLER: &str = "00000000-0000-4000-8000-00000000c02b";
pub(super) const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000c029","name":"Generic Cycler","layout":"normal","mana_cost":"{3}","type_line":"Creature — Beast","oracle_text":"Cycling {2} ({2}, Discard this card: Draw a card.)","power":"2","toughness":"2","keywords":["Cycling"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000c02b","name":"Generic Filler","layout":"normal","mana_cost":"{0}","type_line":"Creature — Beast","oracle_text":"","power":"2","toughness":"2"}"#,
);

pub(super) fn cycling_discards_its_hand_source_as_a_cost_before_drawing() {
    let pack = CardPack::from_json_lines(CARDS).expect("cycling card pack");
    let cycler = pack.id_for_oracle(CYCLER).expect("cycler");
    let filler = pack.id_for_oracle(FILLER).expect("filler");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([29; 16]),
        [29; 32],
        pack,
        [(p1, vec![cycler, cycler, filler]), (p2, vec![filler; 3])],
        2,
    )
    .expect("game");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&p1)
        .expect("player")
        .unlimited_mana = true;
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let source = object_in(&engine, Some(p1), ZoneKind::Hand, CYCLER);
    driver.commit(
        &mut engine,
        p1,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    object_in(&engine, Some(p1), ZoneKind::Graveyard, CYCLER);
    assert!(engine.batches().iter().flat_map(|batch| &batch.events).any(|event| {
        matches!(&event.kind, MagicEventKind::ZoneChanged(batch) if batch.transitions.iter().any(|transition| transition.reason == ZoneMoveReason::Discard(DiscardCause::Cycling)))
    }));
    driver.pass_window(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(p1)))
            .len(),
        0
    );
}
