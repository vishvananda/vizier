use crate::game::{
    MagicCommand, MagicOutcome, Target, TargetSelection,
    test_support::{self, Driver, move_to_zone},
};
use crate::state::{Duration, ObjectRole, ZoneKind};
use crate::{CardPack, MagicEngine};
use vizier_core::{MatchId, PlayerId};

const ORACLE: &str = "00000000-0000-4000-8000-00000000eb02";
const SPELL: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000eb02","name":"Generic Earthbend Test","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Earthbend 2, then earthbend 2.","keywords":["Earthbend"]}"#;
const DESTROY: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000eb03","name":"Generic Earthbend Destruction Test","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Destroy target creature."}"#;

pub(in crate::game) fn earthbend_runtime_layers_persist_and_return_tracks_only_one_incarnation() {
    let pack =
        CardPack::from_json_lines(&format!("{}\n{SPELL}\n{DESTROY}", test_support::CARDS)).unwrap();
    let forest = pack.id_for_oracle(test_support::FOREST).unwrap();
    let spell = pack.id_for_oracle(ORACLE).unwrap();
    let destroy = pack
        .id_for_oracle("00000000-0000-4000-8000-00000000eb03")
        .unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"earthbend-proof1"),
        [43; 32],
        pack,
        [
            (PlayerId(1), vec![forest, spell, destroy, forest]),
            (PlayerId(2), vec![forest; 4]),
        ],
        4,
    )
    .unwrap();
    let hand = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .to_vec();
    let land = hand
        .iter()
        .copied()
        .find(|object| {
            crate::game::trigger_reference::card_definition(
                engine.state.objects().get(*object).unwrap(),
            ) == Some(forest)
        })
        .unwrap();
    let instruction = hand
        .iter()
        .copied()
        .find(|object| {
            crate::game::trigger_reference::card_definition(
                engine.state.objects().get(*object).unwrap(),
            ) == Some(spell)
        })
        .unwrap();
    let destruction = hand
        .iter()
        .copied()
        .find(|object| {
            crate::game::trigger_reference::card_definition(
                engine.state.objects().get(*object).unwrap(),
            ) == Some(destroy)
        })
        .unwrap();
    let permanent =
        crate::game::actions::permanent(PlayerId(1), engine.state.next_timestamp, false);
    move_to_zone(&mut engine, land, ZoneKind::Battlefield, None, permanent, 1);
    let land = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let mut driver = Driver::new();
    driver.next_command = 10;
    driver.enter_main(&mut engine);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell {
            object: instruction,
        },
        String::new(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target choices: {outcome:?}");
    };
    assert_eq!(decision.groups.len(), 2);
    let groups = decision
        .groups
        .iter()
        .map(|group| TargetSelection {
            group_id: group.id,
            targets: vec![Target::Object(land)],
            divisions: Vec::new(),
        })
        .collect();
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChooseTargets {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            groups,
        },
    );
    driver.resolve(&mut engine);
    let current = engine.current_characteristics(land).unwrap();
    assert_eq!(current.power.unwrap().get(), 4);
    assert_eq!(current.toughness.unwrap().get(), 4);
    let haste = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Haste")
        .unwrap();
    assert!(current.keywords.contains(&haste));
    assert!(
        engine
            .state
            .effects()
            .iter()
            .all(|(_, effect)| effect.duration == Duration::Permanent)
    );
    driver.checkpoint(&engine);
    driver.cast_target(&mut engine, PlayerId(1), destruction, Target::Object(land));
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    // The delayed trigger has no target decision and receives the successor.
    let stack = engine.location(ZoneKind::Stack, None);
    driver.checkpoint(&engine);
    let pending = engine
        .pending_trigger_order_decision()
        .expect("order both returns");
    let answer = pending.choose(pending.candidates.clone()).unwrap();
    driver.commit(&mut engine, pending.player, answer);
    assert_eq!(engine.objects_in(stack).len(), 2);
    driver.resolve(&mut engine);
    driver.resolve(&mut engine);
    let returned = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    assert_ne!(returned, land);
    let current = engine.current_characteristics(returned).unwrap();
    assert!(!current.keywords.contains(&haste));
    assert!(
        !current
            .type_line
            .card_types
            .contains(&engine.pack.creature_type().unwrap())
    );
    let ObjectRole::Permanent(permanent) = &engine.state.objects().get(returned).unwrap().role
    else {
        panic!("returned land");
    };
    assert!(permanent.tapped);
    driver.restored.clear();
    move_to_zone(
        &mut engine,
        returned,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        200,
    );
    assert!(engine.objects_in(stack).is_empty());
}
