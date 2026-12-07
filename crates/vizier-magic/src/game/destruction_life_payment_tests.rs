use super::*;
use crate::game::test_support::Driver;
use crate::state::ZoneKind;
use crate::{CardPack, MagicCommand, PuzzleCard, PuzzleSetup};

#[test]
fn first_willing_life_payments_keep_unpaid_lands_until_one_destruction_batch() {
    let active = PlayerId(1);
    let opponent = PlayerId(2);
    let mut engine = puzzle(active, opponent);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let lands = engine.objects_in(battlefield).to_vec();
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(active)))[0];
    driver.commit(
        &mut engine,
        active,
        MagicCommand::CastSpell { object: spell },
    );
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::SuspendedObjectGroup(_)
    ));

    let offer = engine.pending_object_group_decision().unwrap();
    assert_eq!(offer.player, active);
    assert!(matches!(
        driver.submit(
            &mut engine,
            active,
            offer.choose(vec![lands[2]]).unwrap(),
            String::new()
        ),
        MagicOutcome::SuspendedObjectGroup(_)
    ));
    assert_eq!(engine.player(active).unwrap().life.get(), 20);
    assert_eq!(engine.objects_in(battlefield), lands);
    driver.checkpoint(&engine);
    let offer = engine.pending_object_group_decision().unwrap();
    assert_eq!(offer.player, opponent);
    assert!(!offer.candidates.contains(&lands[2]));
    let MagicOutcome::Committed(batch) = driver.submit(
        &mut engine,
        opponent,
        offer.choose(vec![]).unwrap(),
        String::new(),
    ) else {
        panic!("the final answer settles the payments and destruction");
    };
    let destroyed_land_batches = batch.events.iter().filter_map(|event| {
        let MagicEventKind::ZoneChanged(change) = &event.kind else {
            return None;
        };
        let lands = change
            .transitions
            .iter()
            .filter(|transition| transition.from.location == battlefield)
            .map(|transition| transition.old_object)
            .collect::<BTreeSet<_>>();
        (!lands.is_empty()).then_some((change.simultaneous, lands))
    });
    assert_eq!(
        destroyed_land_batches.collect::<Vec<_>>(),
        [(true, lands[..2].iter().copied().collect())]
    );
    assert_eq!(engine.objects_in(battlefield), &lands[2..]);
    assert_eq!(engine.player(active).unwrap().life.get(), 19);
    assert_eq!(engine.player(opponent).unwrap().life.get(), 20);
}

fn puzzle(active: PlayerId, opponent: PlayerId) -> MagicEngine {
    let pack = CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000c10a","name":"Land payment spell","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"For each land, destroy that land unless any player pays 1 life."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000c10b","name":"Payment land","layout":"normal","type_line":"Basic Land — Plains","oracle_text":""}"#,
    ))
    .unwrap();
    let cards = [
        ("Land payment spell", active, ZoneKind::Hand),
        ("Payment land", active, ZoneKind::Battlefield),
        ("Payment land", opponent, ZoneKind::Battlefield),
        ("Payment land", active, ZoneKind::Battlefield),
    ]
    .into_iter()
    .map(|(name, owner, zone)| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    MagicEngine::new_puzzle(
        vizier_core::MatchId([43; 16]),
        [43; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}
