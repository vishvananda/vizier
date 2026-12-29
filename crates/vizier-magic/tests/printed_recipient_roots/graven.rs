//! Printed joined entry/haunt trigger across independent recipient roots.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::common::{finish_payment, pass, submit, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
    TargetSelection, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const DOMINATOR: &str = "5462d711-037b-4c62-9238-c557a66534f8";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const BEETLE: &str = "3f79603a-3173-404e-8c69-b2254c1270dc";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const MURDER: &str = "938b4e2c-88d9-4637-bc00-e228920c9a78";

fn fixture(source_zone: ZoneKind) -> (MagicEngine, u64) {
    // wire_pack uses the production Oracle compiler, draft evidence, artifact
    // construction and runtime cardpack admission for every printed face.
    let pack = wire_pack(include_str!("graven-sources.jsonl"));
    let mut rows = vec![
        (DOMINATOR, A, source_zone),
        (BEAR, B, ZoneKind::Battlefield),
        (BEETLE, A, ZoneKind::Battlefield),
        (MURDER, A, ZoneKind::Hand),
        (MURDER, A, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 6));
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield), 6));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([193; 16]),
        [193; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while engine
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || engine
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (engine, id)
}

fn pt(engine: &MagicEngine, oracle: &str) -> (i64, i64) {
    let object = object_in(engine, None, ZoneKind::Battlefield, oracle);
    let c = engine.current_characteristics(object).unwrap();
    (c.power.unwrap().get(), c.toughness.unwrap().get())
}

#[test]
fn printed_entry_source_and_other_creatures_survive_serialized_roots() {
    let (mut game, mut id) = fixture(ZoneKind::Hand);
    for viewer in [A, B] {
        let initial = root(&game, viewer).expect("initial serialized recipient root");
        assert_eq!(pt(&initial, BEAR), (2, 2));
    }
    tap_mana(&mut game, &mut id, A, PLAINS, 6);
    let source = object_in(&game, Some(A), ZoneKind::Hand, DOMINATOR);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: source },
    );
    finish_payment(&mut game, &mut id, outcome);
    resolve(&mut game, &mut id); // spell resolves; its entry ability waits
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("entry trigger recipient root");
        let mut copy_id = 1000;
        resolve(&mut copy, &mut copy_id);
        assert_eq!(pt(&copy, DOMINATOR), (4, 4));
        assert_eq!(pt(&copy, BEAR), (1, 1));
        assert_eq!(pt(&copy, BEETLE), (1, 1));
    }
}

#[test]
fn printed_haunt_target_and_death_payoff_survive_serialized_roots() {
    let (mut game, mut id) = fixture(ZoneKind::Battlefield);
    tap_mana(&mut game, &mut id, A, SWAMP, 3);
    let source = object_in(&game, None, ZoneKind::Battlefield, DOMINATOR);
    cast_target(&mut game, &mut id, A, MURDER, source);
    for _ in 0..2 {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
        ));
    }
    for _ in 0..6 {
        if game.pending_target_decision().is_some() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
        ));
    }
    let pending = game.pending_target_decision().expect("haunt target");
    let land = object_in(&game, None, ZoneKind::Battlefield, PLAINS);
    let haunted = object_in(&game, None, ZoneKind::Battlefield, BEAR);
    assert!(pending.choose_single(Target::Object(land)).is_none());
    assert!(pending.choose_single(Target::Object(haunted)).is_some());

    let mut owner = root(&game, A).expect("target authority root");
    let land = object_in(&owner, None, ZoneKind::Battlefield, PLAINS);
    let haunted = object_in(&owner, None, ZoneKind::Battlefield, BEAR);
    let decision = owner
        .pending_target_decision()
        .expect("reconstructed target");
    assert!(decision.choose_single(Target::Object(land)).is_none());
    let mut rejected = owner.clone();
    let before = rejected.state().clone();
    let forged = MagicCommand::ChooseTargets {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        groups: vec![TargetSelection {
            group_id: decision.groups[0].id,
            targets: vec![Target::Object(land)],
            divisions: Vec::new(),
        }],
    };
    let mut rejected_id = rejected.pending_command_id().unwrap().0;
    assert!(matches!(
        submit(&mut rejected, &mut rejected_id, A, forged),
        MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
    ));
    assert_eq!(rejected.state(), &before);
    let command = decision.choose_single(Target::Object(haunted)).unwrap();
    owner
        .player_view_action_for_command(&mut ViewerProjection::for_player_view(A, 7), A, &command)
        .expect("recipient binds haunt choice");
    assert!(
        owner
            .player_view_action_for_command(
                &mut ViewerProjection::for_player_view(B, 7),
                B,
                &command
            )
            .is_err()
    );
    let mut root_id = owner.pending_command_id().unwrap().0;
    let outcome = submit(&mut owner, &mut root_id, A, command);
    finish_payment(&mut owner, &mut root_id, outcome);
    resolve(&mut owner, &mut root_id);
    object_in(&owner, None, ZoneKind::Exile, DOMINATOR);
    assert_eq!(pt(&owner, BEETLE), (1, 4));
    for viewer in [A, B] {
        let mut linked = root(&owner, viewer).expect("linked exile recipient root");
        let mut linked_id = 2000;
        tap_mana(&mut linked, &mut linked_id, A, SWAMP, 3);
        let haunted = object_in(&linked, None, ZoneKind::Battlefield, BEAR);
        cast_target(&mut linked, &mut linked_id, A, MURDER, haunted);
        resolve(&mut linked, &mut linked_id);
        for recipient in [A, B] {
            let mut waiting = root(&linked, recipient).expect("haunted death trigger root");
            let mut waiting_id = 3000;
            resolve(&mut waiting, &mut waiting_id);
            assert_eq!(pt(&waiting, BEETLE), (1, 1));
            object_in(&waiting, Some(B), ZoneKind::Graveyard, BEAR);
            object_in(&waiting, None, ZoneKind::Exile, DOMINATOR);
        }
    }
}

#[test]
fn printed_joined_haunt_uses_attributed_shared_clause_in_admitted_pack() {
    use vizier_content_magic::{
        AbilityZone, ReminderPolicy, RulesTextRenderer, TriggerObservationCondition,
    };
    let pack = wire_pack(include_str!("graven-sources.jsonl"));
    let catalog = pack.catalog();
    let death = catalog
        .abilities
        .iter()
        .find(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.observation_condition
                    == Some(TriggerObservationCondition::HauntedCreatureDies)
            })
        })
        .expect("haunted-death observer");
    let entry = catalog
        .abilities
        .iter()
        .find(|ability| {
            ability.owner == death.owner
                && ability.ordinal == death.ordinal
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.to_zone == Some(AbilityZone::Battlefield))
        })
        .expect("same-clause entry observer");
    assert_ne!(entry.trigger, death.trigger);
    assert!(entry.display.is_some());
    assert_eq!(entry.display, death.display);
    let program = catalog.program(entry.programs.resolution.unwrap()).unwrap();
    assert_eq!(
        Some(program),
        death.programs.resolution.and_then(|id| catalog.program(id))
    );
    assert_eq!(entry.captures, program.captures);
    assert_eq!(death.captures, program.captures);
    let report = RulesTextRenderer::new(catalog, ReminderPolicy::None)
        .render_card(pack.id_for_oracle(DOMINATOR).unwrap());
    let text = report
        .plain_text(catalog)
        .expect("complete admitted rules text");
    let joined = "When this creature enters or the creature it haunts dies, each other creature has base power and toughness 1/1 until end of turn.";
    assert_eq!(text.matches(joined).count(), 1, "{text}");
}
