//! A committed roll with an added die records each draw, and replay reads them
//! back in order.
use crate::game::MagicCommand;
use crate::game::test_support::Driver;
use crate::state::{MagicEventKind, ZoneKind};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007d01","name":"Generic Advantage","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"If you would roll one or more dice, instead roll that many dice plus one and ignore the lowest roll."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007d02","name":"Generic Wager","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Roll a d20.\n1—9 | You gain 1 life.\n10—20 | You gain 2 life."}"#,
);

/// Rules 706.2 and 706.6: two dice are rolled and the lower one is ignored.
/// The second draw starts where the first one ended.
#[test]
fn replay_reads_both_draws_of_one_roll_in_order() {
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let cards = [
        ("Generic Advantage", ZoneKind::Battlefield),
        ("Generic Wager", ZoneKind::Hand),
    ]
    .map(|(name, zone)| PuzzleCard {
        definition: pack.id_for_name(name).expect(name),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .to_vec();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([245; 16]),
        [246; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let mut driver = Driver::new();
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: spell },
    );
    driver.resolve(&mut engine);

    let draws: Vec<_> = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| {
            if let MagicEventKind::RandomOutcome(outcome) = &event.kind
                && outcome.draw.domain == 20
            {
                return Some(**outcome);
            }
            None
        })
        .collect();
    assert_eq!(draws.len(), 2);
    assert_eq!(draws[1].rng_before, draws[0].rng_after);
    let highest = draws[0].draw.result.max(draws[1].draw.result) + 1;
    let gained = if highest >= 10 { 2 } else { 1 };
    assert_eq!(
        engine.player(PlayerId(1)).expect("player").life.get(),
        20 + gained
    );
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("replay"),
        engine.state
    );
}
