use crate::game::{AbilityActivation, MagicCommand, MagicCommandMeta, MagicEngine, PlayerId};
use crate::state::ZoneKind;
use crate::{CardPack, CommandOrigin};
use vizier_core::{ActorId, ClientCommandId, MatchId};

fn meta(engine: &MagicEngine, player: PlayerId, command: u64) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    }
}

pub(crate) fn disguise_profile_and_special_actions_share_morph_owner() {
    let sources = [
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d168","name":"Generic Disguise Subject","layout":"normal","mana_cost":"{7}","type_line":"Creature — Beast","oracle_text":"Flying\nDisguise {2}{U}","power":"4","toughness":"5","keywords":["Flying","Disguise"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d169","name":"Generic Plain Subject","layout":"normal","mana_cost":"{7}","type_line":"Creature — Beast","oracle_text":"","power":"4","toughness":"5"}"#,
    ];
    let pack = CardPack::from_json_lines(&sources.join("\n")).expect("pack");
    let disguise = pack
        .id_for_oracle("00000000-0000-4000-8000-00000000d168")
        .expect("subject");
    let plain = pack
        .id_for_oracle("00000000-0000-4000-8000-00000000d169")
        .expect("plain");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"disguise-actions"),
        [23; 32],
        pack,
        [(p1, vec![disguise, plain]), (p2, vec![plain, plain])],
        2,
    )
    .expect("engine");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&p1)
        .expect("player")
        .unlimited_mana = true;
    let subject = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(p1)))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(disguise))
        .expect("hand");
    let ability = super::super::morph::ability(&engine, subject)
        .expect("disguise")
        .ordinal;
    assert!(super::super::morph::is_morph_action(
        &engine,
        AbilityActivation {
            source: subject,
            ability_ordinal: ability
        }
    ));
    assert!(!super::super::morph::is_morph_action(
        &engine,
        AbilityActivation {
            source: subject,
            ability_ordinal: ability + 1
        }
    ));
    let metadata = meta(&engine, p1, 1);
    assert!(super::super::morph::execute(&mut engine, metadata, subject).accepted_boundary());
    for (player, command) in [(p1, 2), (p2, 3)] {
        let metadata = meta(&engine, player, command);
        assert!(
            engine
                .submit(metadata, MagicCommand::PassPriority)
                .accepted_boundary()
        );
    }
    let subject = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let current = engine
        .rules_query()
        .current_characteristics(subject)
        .expect("characteristics");
    assert_eq!(current.power, Some(2.into()));
    assert_eq!(current.toughness, Some(2.into()));
    assert_eq!(current.colors, vizier_content_magic::ColorSet::default());
    assert!(current.keywords.is_empty(), "printed flying is hidden");
    assert_eq!(current.abilities.len(), 1);
    let ward = engine
        .pack
        .catalog()
        .ability(current.abilities[0])
        .expect("ward");
    assert_eq!(
        engine
            .pack
            .catalog()
            .registries
            .mechanics
            .id_for("disguise.ward"),
        Some(ward.mechanic)
    );
    let metadata = meta(&engine, p1, 4);
    assert!(super::super::morph::execute(&mut engine, metadata, subject).accepted_boundary());
    assert!(
        engine.stack_objects().is_empty(),
        "turning face up is a special action"
    );
    let current = engine
        .rules_query()
        .current_characteristics(subject)
        .expect("face up");
    assert_eq!(current.power, Some(4.into()));
    assert_eq!(current.toughness, Some(5.into()));
    assert_eq!(current.keywords.len(), 2);
    assert_eq!(current.abilities.len(), 1, "ward disappears face up");
}

#[test]
fn disguise_and_manifest_profiles_coexist_and_do_not_follow_reentry() {
    use crate::game::test_support::{Driver, engine_with_card_source_and_opening, move_to_zone};
    use crate::state::{MagicEventKind, ObjectRole, RulesSource};
    const SUBJECT: &str = "00000000-0000-4000-8000-00000000d168";
    crate::game::megamorph_tests::counter_is_atomic_and_special_action_replays();
    crate::game::megamorph_tests::ordinary_morph_does_not_receive_megamorph_counter();
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d168","name":"Generic Profile Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Flying\nDisguise {0}","power":"4","toughness":"5","keywords":["Flying","Disguise"]}"#;
    let mut engine = engine_with_card_source_and_opening(
        MatchId([168; 16]),
        source,
        &[SUBJECT; 4],
        &[SUBJECT; 4],
        2,
    );
    let player = PlayerId(1);
    let hand = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .to_vec();
    let mut driver = Driver::new();
    let tags = [
        super::super::manifest::MANIFEST_FACE_DOWN,
        super::super::morph::DISGUISE_FACE_DOWN,
    ];
    assert_ne!(tags[0], tags[1]);
    for (object, tag) in hand.iter().copied().zip(tags) {
        let before = engine
            .state
            .objects()
            .get(object)
            .unwrap()
            .representation
            .card_like()
            .unwrap()
            .face
            .clone();
        let mut after = before.clone();
        after.face_down = Some(tag);
        assert!(
            engine
                .commit(
                    driver.meta(&engine, player),
                    RulesSource::Rule(tag),
                    vec![MagicEventKind::FaceStateChanged {
                        object,
                        before,
                        after
                    }]
                )
                .accepted_boundary()
        );
        let role = crate::game::actions::permanent(player, engine.state.next_timestamp, false);
        move_to_zone(
            &mut engine,
            object,
            ZoneKind::Battlefield,
            None,
            role,
            100 + u64::from(object.slot),
        );
    }
    let objects = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    for (object, expected_abilities) in objects.iter().copied().zip([0, 1]) {
        let current = engine
            .rules_query()
            .current_characteristics(object)
            .unwrap();
        assert_eq!(current.power, Some(2.into()));
        assert_eq!(current.abilities.len(), expected_abilities);
        assert!(current.keywords.is_empty());
    }
    driver.checkpoint(&engine);
    let disguised = objects[1];
    move_to_zone(
        &mut engine,
        disguised,
        ZoneKind::Hand,
        Some(player),
        ObjectRole::ZoneCard,
        200,
    );
    let returned = engine.objects_in(engine.location(ZoneKind::Hand, Some(player)))[0];
    assert_ne!(returned, disguised);
    let role = crate::game::actions::permanent(player, engine.state.next_timestamp, false);
    move_to_zone(
        &mut engine,
        returned,
        ZoneKind::Battlefield,
        None,
        role,
        201,
    );
    let reentered = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|id| *id != objects[0])
        .unwrap();
    let current = engine
        .rules_query()
        .current_characteristics(reentered)
        .unwrap();
    assert_eq!(current.power, Some(4.into()));
    assert!(current.abilities.iter().all(|id| {
        engine.pack.catalog().ability(*id).unwrap().mechanic
            != engine
                .pack
                .catalog()
                .registries
                .mechanics
                .id_for("disguise.ward")
                .unwrap()
    }));
    assert_eq!(
        engine
            .rules_query()
            .current_characteristics(objects[0])
            .unwrap()
            .abilities
            .len(),
        0
    );
    driver.checkpoint(&engine);
}
