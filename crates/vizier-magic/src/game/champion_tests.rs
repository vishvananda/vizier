//! Resolution choices, replay checkpoints, and exact-incarnation links.
use crate::game::test_support::{Driver, object_in};
use crate::state::{
    MagicEventKind, ObjectRole, RegionPlacement, RulesSource, ZoneChangeRequest, ZoneKind,
};
use crate::{
    CardPack, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    Target,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};
const HOST: &str = "00000000-0000-4000-8000-00000000c072";
const DONOR: &str = "00000000-0000-4000-8000-00000000c073";
const KILL: &str = "00000000-0000-4000-8000-00000000c074";

fn puzzle() -> MagicEngine {
    let cards = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000c072","name":"Generic Champion","layout":"normal","mana_cost":"{0}","type_line":"Creature — Elemental","power":"3","toughness":"3","oracle_text":"Champion a creature","keywords":["Champion"]}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000c073","name":"Generic Shrouded Donor","layout":"normal","type_line":"Creature — Elemental","power":"1","toughness":"2","oracle_text":"Shroud","keywords":["Shroud"]}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000c074","name":"Generic Removal","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Destroy target creature."}"#,
    );
    let extra = r#"{"oracle_id":"00000000-0000-4000-8000-00000000c075","name":"Generic Different Champion","layout":"normal","mana_cost":"{0}","type_line":"Creature — Elemental","power":"3","toughness":"3","oracle_text":"Champion an Elemental","keywords":["Champion"]}"#;
    let pack = CardPack::from_json_lines(&format!("{cards}\n{extra}")).unwrap();
    let cards = [
        (HOST, ZoneKind::Hand),
        (DONOR, ZoneKind::Battlefield),
        (KILL, ZoneKind::Hand),
    ]
    .into_iter()
    .map(|(id, zone)| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    MagicEngine::new_puzzle(
        MatchId([72; 16]),
        [72; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn choose(engine: &mut MagicEngine, driver: &mut Driver) -> crate::PendingObjectChoiceDecision {
    let host = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, HOST);
    driver.commit(
        engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: host },
    );
    for _ in 0..8 {
        match driver.pass_holder(engine) {
            MagicOutcome::SuspendedObjectChoice(choice) => {
                driver.next_command = engine.pending_command_id().unwrap().0;
                return choice;
            }
            MagicOutcome::Committed(_) => {}
            outcome => panic!("champion entry: {outcome:?}"),
        }
    }
    panic!("champion must request its non-targeting choice");
}

pub(super) fn champion_choice_checkpoint_exiles_shroud_and_return_uses_exact_link() {
    let mut engine = puzzle();
    let mut driver = Driver::new();
    let donor = object_in(&engine, None, ZoneKind::Battlefield, DONOR);
    let decision = choose(&mut engine, &mut driver);
    assert_eq!(decision.candidates, vec![donor]);
    let ObjectRole::StackAbility(mut wrong_link) = engine
        .state
        .active_object(decision.source)
        .unwrap()
        .role
        .clone()
    else {
        panic!("champion trigger")
    };
    let other = engine
        .pack
        .id_for_name("Generic Different Champion")
        .unwrap();
    let leave = engine
        .pack
        .abilities(other)
        .into_iter()
        .find(|definition| {
            definition
                .programs
                .resolution
                .and_then(|id| engine.pack.catalog().program(id))
                == Some(&vizier_content_magic::champion_program::leave())
        })
        .unwrap();
    wrong_link.definition = leave.id;
    wrong_link.program = leave.programs.resolution.unwrap();
    driver.checkpoint(&engine);
    driver.commit(&mut engine, PlayerId(1), decision.choose(donor).unwrap());
    assert!(
        super::returning(&engine, &wrong_link)
            .is_ok_and(|(ended, moved)| ended.is_empty() && moved.is_empty()),
        "a different ability definition with the same group number must not return this card"
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
    driver.checkpoint(&engine);
    let host = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let kill = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, KILL);
    driver.cast_target(&mut engine, PlayerId(1), kill, Target::Object(host));
    driver.pass_window(&mut engine);
    // The card remains exiled until the separate leave trigger resolves.
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
    driver.pass_window(&mut engine);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .is_empty()
    );
    let returned = object_in(&engine, None, ZoneKind::Battlefield, DONOR);
    assert_ne!(returned, donor);
}

fn move_card(engine: &mut MagicEngine, object: ObjectId, zone: ZoneKind) -> ObjectId {
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            object,
            engine.state.root_game,
            engine.location(zone, (zone == ZoneKind::Graveyard).then_some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let next = batch.transitions[0].successors[0].object.id;
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(engine.state.next_event.0 + 1000),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Object(crate::state::ObjectReference::Live(object)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    next
}

pub(super) fn champion_does_not_return_a_departed_then_reexiled_successor() {
    let mut engine = puzzle();
    let mut driver = Driver::new();
    let donor = object_in(&engine, None, ZoneKind::Battlefield, DONOR);
    let decision = choose(&mut engine, &mut driver);
    driver.commit(&mut engine, PlayerId(1), decision.choose(donor).unwrap());
    let exiled = engine.objects_in(engine.location(ZoneKind::Exile, None))[0];
    let grave = move_card(&mut engine, exiled, ZoneKind::Graveyard);
    let successor = move_card(&mut engine, grave, ZoneKind::Exile);
    assert_ne!(successor, exiled);
    driver.next_command = engine.state.next_event.0 + 2000;
    let host = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let kill = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, KILL);
    driver.cast_target(&mut engine, PlayerId(1), kill, Target::Object(host));
    driver.pass_window(&mut engine);
    driver.pass_window(&mut engine);
    assert_eq!(
        engine.objects_in(engine.location(ZoneKind::Exile, None)),
        &[successor]
    );
}
