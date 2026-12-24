//! A delayed nonattacker trigger retains a turn that ended before its end step.
use super::{projected_view, truth};
use crate::game::test_support::Driver;
use crate::state::{
    MagicEventKind, PhaseKind, PriorityState, RuleTag, RulesSource, StepKind, TurnId, TurnPlayer,
    ZoneKind,
};
use crate::{
    CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId, StateRevision};

const ACTIVE: PlayerId = PlayerId(1);
const CASTER: PlayerId = PlayerId(2);
const ATTACKER: &str = "Siren Witness Attacker";
const NONATTACKER: &str = "Siren Witness Bystander";
const LATE_CREATURE: &str = "Siren Witness Late Arrival";
const SOURCE: &str = r#"{"oracle_id":"269fc857-a052-4f0a-9759-467ccf42bebb","name":"Siren's Call","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Cast this spell only during an opponent's turn, before attackers are declared.\nCreatures the active player controls attack this turn if able.\nAt the beginning of the next end step, destroy all non-Wall creatures that player controls that didn't attack this turn. Ignore this effect for each creature the player didn't control continuously since the beginning of the turn."}
{"oracle_id":"00000000-0000-4000-8000-000000000c11","name":"Siren Witness Attacker","layout":"normal","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}
{"oracle_id":"00000000-0000-4000-8000-000000000c12","name":"Siren Witness Bystander","layout":"normal","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}
{"oracle_id":"00000000-0000-4000-8000-000000000c13","name":"Island","layout":"normal","type_line":"Basic Land — Island","oracle_text":"({T}: Add {U}.)"}
{"oracle_id":"00000000-0000-4000-8000-000000000c14","name":"Siren Witness Late Arrival","layout":"normal","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}"#;

#[test]
fn delayed_destruction_remembers_the_player_and_attacks_from_its_registered_turn() {
    let (mut native, mut driver) = after_registered_attack();
    stage_late_arrival(&mut native, &mut driver);
    skip_to_next_postcombat_main(&mut native, &mut driver);
    driver.checkpoint(&native);
    for viewer in [ACTIVE, CASTER] {
        let mut root = independent(&native, viewer);
        let mut decisions = Driver::new();
        decisions.pass_window(&mut root);
        assert_eq!(root.stack_objects().len(), 1, "next end step trigger");
        let mut stacked_root = independent(&root, viewer);
        Driver::new().resolve(&mut stacked_root);
        assert_survivors(&stacked_root);
    }
    driver.pass_window(&mut native);
    assert_eq!(
        native.stack_objects().len(),
        1,
        "native next end step trigger"
    );
    driver.resolve(&mut native);
    assert_survivors(&native);
}

fn after_registered_attack() -> (MagicEngine, Driver) {
    let pack = CardPack::from_json_lines(SOURCE).expect("fixture pack");
    let board = ZoneKind::Battlefield;
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: [
            (ATTACKER, ACTIVE, board, false),
            (NONATTACKER, ACTIVE, board, true),
            (LATE_CREATURE, ACTIVE, ZoneKind::Hand, false),
            ("Island", CASTER, board, false),
            ("Siren's Call", CASTER, ZoneKind::Hand, false),
            ("Island", ACTIVE, ZoneKind::Library, false),
            ("Island", CASTER, ZoneKind::Library, false),
        ]
        .into_iter()
        .map(|(name, owner, zone, tapped)| PuzzleCard {
            definition: pack.id_for_name(name).expect("fixture card"),
            owner,
            zone,
            tapped,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect(),
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([115; 16]), [116; 32], pack, &setup)
        .expect("registered-turn fixture");
    let mut driver = Driver::new();
    driver.commit(&mut engine, ACTIVE, MagicCommand::PassPriority);
    let activation = engine.available_mana_abilities(CASTER)[0];
    driver.commit(
        &mut engine,
        CASTER,
        MagicCommand::ActivateManaAbility { activation },
    );
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(CASTER)))[0];
    driver.commit(
        &mut engine,
        CASTER,
        MagicCommand::CastSpell { object: spell },
    );
    driver.resolve(&mut engine);
    let attack = engine.pack.id_for_name(ATTACKER).unwrap();
    let attacker = engine
        .objects_in(engine.location(board, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(attack))
        .expect("attacker");
    for _ in 0..8 {
        if engine.active_flow().turn.step == Some(StepKind::DeclareAttackers) {
            break;
        }
        assert!(matches!(
            driver.pass_holder(&mut engine),
            MagicOutcome::Committed(_)
        ));
    }
    driver.commit(
        &mut engine,
        ACTIVE,
        MagicCommand::DeclareAttackers {
            attackers: vec![attacker],
            defender: CASTER,
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        },
    );
    (engine, driver)
}

fn stage_late_arrival(engine: &mut MagicEngine, driver: &mut Driver) {
    let card = engine.objects_in(engine.location(ZoneKind::Hand, Some(ACTIVE)))[0];
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let request = crate::game::zone_move::plan(
        engine.rules_query(),
        &crate::state::TargetRef::Object(card),
        battlefield,
        ACTIVE,
    )
    .unwrap()
    .unwrap();
    let batch = engine.zone_batch(&[request]).unwrap();
    stage_fixture(engine, driver, vec![MagicEventKind::ZoneChanged(batch)]);
}

fn skip_to_next_postcombat_main(engine: &mut MagicEngine, driver: &mut Driver) {
    // No shipped spell currently ends the turn. Stage the skipped interval
    // with the same reducer used for trusted scenario setup, then let the next
    // actual end step fire the native delayed registration.
    let game = engine.state.active_game_id();
    let flow = engine.active_flow_id();
    let before = engine.active_flow().turn.clone();
    let mut after = crate::game::turn::with_part(&before, PhaseKind::PostcombatMain, None).unwrap();
    after.turn = TurnId(before.turn.0 + 1);
    after.ordinal += 1;
    after.started_at = engine.state.next_timestamp;
    after.player = TurnPlayer::Active(CASTER);
    after.normal_turn_player = CASTER;
    std::sync::Arc::make_mut(&mut after.player_turn_starts).insert(CASTER, after.started_at);
    let events = vec![
        MagicEventKind::CombatChanged {
            game,
            flow,
            before: engine.active_flow().combat.clone().map(Box::new),
            after: None,
        },
        MagicEventKind::TurnChanged {
            game,
            flow,
            before,
            after,
        },
        MagicEventKind::PriorityChanged {
            game,
            flow,
            before: engine.active_flow().priority.clone(),
            after: PriorityState::Window {
                holder: CASTER,
                started_with: CASTER,
                passed: Vec::new(),
                revision: StateRevision(engine.state.revision.0 + 1),
            },
        },
    ];
    stage_fixture(engine, driver, events);
}

fn stage_fixture(engine: &mut MagicEngine, driver: &mut Driver, events: Vec<MagicEventKind>) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(driver.next_command),
        actor: ActorId(1),
        player: ACTIVE,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    assert!(matches!(
        engine.commit(meta, RulesSource::Rule(RuleTag(997)), events),
        MagicOutcome::Committed(_)
    ));
    driver.next_command += 1;
}

fn independent(engine: &MagicEngine, viewer: PlayerId) -> MagicEngine {
    let view = projected_view(engine, viewer);
    let graph = view.recipient().graph();
    let (root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([117; 16]),
        [118; 32],
        engine.card_pack().clone(),
        graph,
        &truth(engine, graph),
    )
    .expect("independent root with exact registered turn");
    root
}

fn assert_survivors(engine: &MagicEngine) {
    for (name, zone, player) in [
        (ATTACKER, ZoneKind::Battlefield, None),
        (LATE_CREATURE, ZoneKind::Battlefield, None),
        (NONATTACKER, ZoneKind::Graveyard, Some(ACTIVE)),
    ] {
        let definition = engine.pack.id_for_name(name).unwrap();
        assert!(
            engine
                .objects_in(engine.location(zone, player))
                .iter()
                .any(|object| engine.card_definition(*object) == Some(definition)),
            "{name} in {zone:?}"
        );
    }
}
