//! A node-lowered prepare entry grants its controller the linked spell copy.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ARTISAN: &str = "03931270-504a-4b0b-af3f-918bf124ea07";
const MOUNTAIN: &str = "00000000-0000-4000-8000-00000000ca21";
const LAND: &str = "00000000-0000-4000-8000-00000000ca22";

#[test]
fn node_prepared_entry_links_a_castable_copy_and_unprepares_on_cast() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Maelstrom Artisan // Rocket Volley","layout":"prepare","keywords":["Haste","Prepared"],"card_faces":[{{"name":"Maelstrom Artisan","mana_cost":"{{1}}{{R}}{{R}}","type_line":"Creature — Minotaur Sorcerer","power":"3","toughness":"2","oracle_text":"Haste\nThis creature enters prepared. (While it's prepared, you may cast a copy of its spell. Doing so unprepares it.)"}},{{"name":"Rocket Volley","mana_cost":"{{1}}{{R}}","type_line":"Sorcery","oracle_text":"Destroy target nonbasic land."}}]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Mountain","layout":"normal","type_line":"Basic Land — Mountain","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Nonbasic Witness","layout":"normal","type_line":"Land","oracle_text":"This land enters tapped."}}"#
        ),
        ARTISAN, MOUNTAIN, LAND
    );
    let pack = node_fixture_pack(&source);
    let place = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        place(ARTISAN, A, ZoneKind::Hand),
        place(LAND, B, ZoneKind::Battlefield),
    ];
    cards.extend((0..5).map(|_| place(MOUNTAIN, A, ZoneKind::Battlefield)));
    cards.extend([
        place(MOUNTAIN, A, ZoneKind::Library),
        place(MOUNTAIN, B, ZoneKind::Library),
    ]);
    let mut engine = MagicEngine::new_puzzle(
        MatchId([101; 16]),
        [101; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    for _ in 0..3 {
        let activation = engine.available_mana_abilities(A)[0];
        driver.commit(
            &mut engine,
            A,
            MagicCommand::ActivateManaAbility { activation },
        );
    }
    let card = object_in(&engine, Some(A), ZoneKind::Hand, ARTISAN);
    driver.commit(&mut engine, A, MagicCommand::CastSpell { object: card });
    driver.resolve(&mut engine);
    let permanent = object_in(&engine, None, ZoneKind::Battlefield, ARTISAN);
    let copy = engine
        .prepared_spell_copy(permanent)
        .expect("entry prepares the real card");
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    let denied = driver.submit(
        &mut engine,
        B,
        MagicCommand::CastSpell { object: copy },
        String::new(),
    );
    assert!(
        matches!(denied, MagicOutcome::Rejected(_)),
        "opponent cannot cast the prepared copy: {denied:?}"
    );
    driver.next_command += 1;
    for _ in 0..2 {
        let activation = engine.available_mana_abilities(A)[0];
        driver.commit(
            &mut engine,
            A,
            MagicCommand::ActivateManaAbility { activation },
        );
    }
    let land = object_in(&engine, None, ZoneKind::Battlefield, LAND);
    driver.cast_target(&mut engine, A, copy, Target::Object(land));
    assert!(
        engine.prepared_spell_copy(permanent).is_none(),
        "casting unprepares immediately"
    );
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    object_in(&engine, Some(B), ZoneKind::Graveyard, LAND);
    assert!(engine.state.active_object(permanent).is_some());
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}
