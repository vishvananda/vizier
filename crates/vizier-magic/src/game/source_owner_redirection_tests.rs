//! A source-only redirection cannot follow a card through a zone change.
use crate::game::test_support::{Driver, object_in};
use crate::state::{
    MagicEventKind, ObjectReference, ObjectRole, RegionPlacement, RuleTag, RulesSource,
    StackAbilityKind, TypedValue, ZoneChangeRequest, ZoneKind,
};
use crate::{
    AbilityActivation, CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId, ValidateDomain};

const INCARNATION: &str = "6e49a5b8-6bc4-4c7b-82c1-957f1fb0ca5f";
const BOUNCE: &str = "00000000-0000-4000-8000-000000000971";
const DAMAGE: &str = "00000000-0000-4000-8000-000000000972";
const CARDS: &str = concat!(
    r#"{"oracle_id":"6e49a5b8-6bc4-4c7b-82c1-957f1fb0ca5f","name":"Personal Incarnation","layout":"normal","mana_cost":"{3}{W}{W}{W}","type_line":"Creature — Avatar Incarnation","oracle_text":"{0}: The next 1 damage that would be dealt to this creature this turn is dealt to its owner instead. Only this creature's owner may activate this ability.\nWhen this creature dies, its owner loses half their life, rounded up.","power":"6","toughness":"6"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000971","name":"Bounce Proof","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Return target creature to its owner's hand."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000972","name":"Damage Proof","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Damage Proof deals 3 damage to any target."}"#,
);

#[test]
fn departed_source_redirection_resolves_without_linking_its_successor() {
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let setup = crate::PuzzleSetup {
        life: [20, 20],
        cards: [
            (INCARNATION, ZoneKind::Battlefield),
            (BOUNCE, ZoneKind::Hand),
            (DAMAGE, ZoneKind::Hand),
        ]
        .map(|(oracle, zone)| crate::PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PlayerId(1),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .into(),
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([97; 16]), [97; 32], pack, &setup).unwrap();
    let initial = engine.state.clone();
    let mut driver = Driver::new();
    let source = object_in(&engine, None, ZoneKind::Battlefield, INCARNATION);
    let role = engine.state.objects().get(source).unwrap().role.clone();
    let bounce = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BOUNCE);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    driver.cast_target(
        &mut engine,
        PlayerId(1),
        bounce,
        crate::Target::Object(source),
    );
    driver.resolve(&mut engine);
    let stack = engine.stack_objects()[0];
    let ObjectRole::StackAbility(ability) = &engine.state.objects().get(stack).unwrap().role else {
        panic!("ability")
    };
    assert_eq!(ability.kind, StackAbilityKind::Activated);
    let ObjectReference::LastKnown(retained) = ability.source else {
        panic!("departed source")
    };
    let successor = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, INCARNATION);
    let new_source = return_to_battlefield(&mut engine, successor, role);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    let effect = engine
        .state
        .effects()
        .iter()
        .next()
        .expect("retained shield")
        .1;
    assert_eq!(
        effect.captured,
        vec![
            TypedValue::Player(PlayerId(1)),
            TypedValue::Object(ObjectReference::LastKnown(retained))
        ]
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        engine
            .semantic_reference_graph(viewer)
            .expect("recipient export");
    }
    let damage = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, DAMAGE);
    driver.cast_target(
        &mut engine,
        PlayerId(1),
        damage,
        crate::Target::Object(new_source),
    );
    driver.resolve(&mut engine);
    let ObjectRole::Permanent(permanent) = &engine.state.objects().get(new_source).unwrap().role
    else {
        panic!("successor")
    };
    assert_eq!(permanent.damage.marked.get(), 3);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 20);
    ValidateDomain::validate(&engine.state).unwrap();
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}

fn return_to_battlefield(
    engine: &mut MagicEngine,
    object: vizier_core::ObjectId,
    role: ObjectRole,
) -> vizier_core::ObjectId {
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            object,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            role,
        )])
        .unwrap();
    let returned = batch.transitions[0].successors[0].object.id;
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1000),
            actor: ActorId(101),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(997)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(
        matches!(outcome, crate::MagicOutcome::Committed(_)),
        "{outcome:?}"
    );
    returned
}
