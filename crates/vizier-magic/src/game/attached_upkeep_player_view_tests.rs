//! A captured controller's optional random discard uses issued scalar actions.
use super::{A, B, pass, region, submit, view_roundtrip_and_root};
use vizier_core::{ActorId, ClientCommandId, MatchId};
use vizier_magic_wire::state::{DecisionValue, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, ViewerProjection,
};

const UPKEEP: &str = "Enchant creature\nEnchanted creature doesn't untap during its controller's untap step.\nAt the beginning of the upkeep of enchanted creature's controller, that player may discard a card at random. If the player does, untap that creature.";
const ATTACK: &str = "Enchant creature\nWhenever enchanted creature attacks, put a +1/+1 counter on it. Then if it has three or more +1/+1 counters on it, sacrifice this Aura.\nWhen you sacrifice this Aura, draw two cards.";
const DEATH: &str =
    "Enchant creature\nWhen enchanted creature dies, target player discards two cards.";

fn fixture(text: &str, hand: bool, counters: u32) -> MagicEngine {
    let source = [
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000ab01","name":"Generic Random Discard Attachment","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":text,"keywords":["Enchant"]}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000ab02","name":"Generic Discard Host","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"1","toughness":"2","oracle_text":""}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000ab03","name":"Generic Wire Host Removal","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Destroy target creature."}),
    ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
    let artifact = crate::game::test_support::oracle_fixture_artifact(&source);
    let pack = vizier_magic_wire::CardPack::from_artifact(&artifact).unwrap();
    let aura = pack
        .id_for_name("Generic Random Discard Attachment")
        .unwrap();
    let host = pack.id_for_name("Generic Discard Host").unwrap();
    let mut cards = vec![
        PuzzleCard {
            definition: aura,
            owner: A,
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: Some(1),
        },
        PuzzleCard {
            definition: host,
            owner: B,
            zone: ZoneKind::Battlefield,
            tapped: true,
            plus_one_counters: counters,
            attached_to: None,
        },
    ];
    if hand {
        cards.push(PuzzleCard {
            definition: host,
            owner: B,
            zone: ZoneKind::Hand,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        });
    }
    cards.push(PuzzleCard {
        definition: pack.id_for_name("Generic Wire Host Removal").unwrap(),
        owner: A,
        zone: ZoneKind::Hand,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    });
    for player in [A, B] {
        for _ in 0..4 {
            cards.push(PuzzleCard {
                definition: host,
                owner: player,
                zone: ZoneKind::Library,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            });
        }
    }
    MagicEngine::new_puzzle(
        MatchId([0xab; 16]),
        [0xab; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn views(engine: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(engine, viewer, "attached-random-discard", stage);
    }
}

pub(super) fn exercise() {
    attack_capture();
    death_discard();
    for (hand, answer) in [(true, true), (true, false), (false, false)] {
        let mut engine = fixture(UPKEEP, hand, 0);
        let initial = engine.state().clone();
        let mut id = 1;
        views(&engine, "initial");
        for _ in 0..40 {
            if engine.project(A).turn.active_player == Some(B) {
                break;
            }
            let flow = engine.state().active_flow_context().unwrap().flow();
            let outcome = match &flow.priority {
                PriorityState::Window { .. } => pass(&mut engine, &mut id),
                PriorityState::Unavailable
                    if flow.turn.step == Some(StepKind::DeclareAttackers) =>
                {
                    submit(
                        &mut engine,
                        &mut id,
                        A,
                        MagicCommand::DeclareAttackers {
                            attackers: Vec::new(),
                            defender: B,
                            bands: Vec::new(),
                            attacker_defenders: Vec::new(),
                        },
                    )
                }
                PriorityState::Unavailable if flow.turn.step == Some(StepKind::DeclareBlockers) => {
                    submit(
                        &mut engine,
                        &mut id,
                        B,
                        MagicCommand::DeclareBlockers { blocks: Vec::new() },
                    )
                }
                other => panic!("turn progress: {other:?}, {:?}", flow.turn.step),
            };
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        }
        assert_eq!(engine.project(A).turn.active_player, Some(B));
        views(&engine, "upkeep trigger");
        pass(&mut engine, &mut id);
        let result = pass(&mut engine, &mut id);
        if hand {
            assert!(
                matches!(
                    result,
                    MagicOutcome::SuspendedValueChoice(_) | MagicOutcome::Committed(_)
                ),
                "{result:?}"
            );
            let decision = engine
                .pending_value_decision()
                .expect("optional discard decision");
            assert_eq!(decision.player, B);
            views(&engine, "scalar choice");
            let command = MagicCommand::ChooseValue {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                value: DecisionValue::Bool(answer),
            };
            let mut projection = ViewerProjection::for_player_view(B, 7);
            let action = engine
                .player_view_action_for_command(&mut projection, B, &command)
                .unwrap();
            let (meta, bound) = engine
                .player_view_dispatch(&mut projection, &action, ActorId(102), ClientCommandId(id))
                .unwrap();
            let mut restored = MagicEngine::from_serialization_record(
                engine.card_pack().clone(),
                engine.serialization_record(),
            )
            .unwrap();
            let outcome = engine.submit(meta, bound.clone());
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
            assert_eq!(restored.submit(meta, bound), outcome);
            assert_eq!(
                restored.serialization_record(),
                engine.serialization_record()
            );
        } else {
            assert!(engine.pending_value_decision().is_none());
        }
        views(&engine, "resolved");
        assert_eq!(
            region(&engine, B, ZoneKind::Graveyard).len(),
            usize::from(hand && answer)
        );
        let host =
            engine
                .state()
                .active_objects()
                .find(|(_, row)| {
                    row.location
                        == engine
                            .state()
                            .active_flow_context()
                            .unwrap()
                            .location(ZoneKind::Battlefield, None)
                            .unwrap()
                        && row.representation.card_like().and_then(
                            vizier_magic_wire::state::CardLikeRepresentation::card_definition,
                        ) == engine.card_pack().id_for_name("Generic Discard Host")
                })
                .unwrap()
                .1;
        let vizier_magic_wire::state::ObjectRole::Permanent(permanent) = &host.role else {
            panic!("host");
        };
        assert_eq!(permanent.tapped, !(hand && answer));
        assert_eq!(
            MagicEngine::production_replay(initial, engine.batches()).unwrap(),
            *engine.state()
        );
    }
}

fn object(engine: &MagicEngine, name: &str, zone: ZoneKind) -> vizier_core::ObjectId {
    let definition = engine.card_pack().id_for_name(name).unwrap();
    let context = engine.state().active_flow_context().unwrap();
    let objects = match zone {
        ZoneKind::Battlefield => context
            .objects_in(context.location(zone, None).unwrap())
            .unwrap(),
        ZoneKind::Hand => context
            .objects_in(context.location(zone, Some(A)).unwrap())
            .unwrap(),
        _ => panic!("fixture lookup zone"),
    };
    context
        .objects()
        .find_map(|(id, row)| {
            (objects.contains(&id)
                && row.representation.card_like()?.card_definition()? == definition)
                .then_some(id)
        })
        .unwrap()
}

fn issue(
    engine: &mut MagicEngine,
    id: &mut u64,
    player: vizier_core::PlayerId,
    command: &MagicCommand,
) -> MagicOutcome {
    let mut projection = ViewerProjection::for_player_view(player, 7);
    let action = engine
        .player_view_action_for_command(&mut projection, player, command)
        .unwrap();
    let (meta, bound) = engine
        .player_view_dispatch(
            &mut projection,
            &action,
            ActorId(100 + u64::from(player.0)),
            ClientCommandId(*id),
        )
        .unwrap();
    let outcome = engine.submit(meta, bound);
    if matches!(outcome, MagicOutcome::Committed(_)) {
        *id += 1;
    }
    outcome
}

fn attack_capture() {
    let mut engine = fixture(ATTACK, false, 2);
    let mut id = 1;
    views(&engine, "attack initial");
    for _ in 0..60 {
        let view = engine.project(A);
        if view.turn.active_player == Some(B) && view.turn.step == Some(StepKind::DeclareAttackers)
        {
            break;
        }
        let active = view.turn.active_player.unwrap();
        let defender = if active == A { B } else { A };
        let result = if view.priority.holder.is_some() {
            pass(&mut engine, &mut id)
        } else if view.turn.step == Some(StepKind::DeclareAttackers) {
            submit(
                &mut engine,
                &mut id,
                active,
                MagicCommand::DeclareAttackers {
                    attackers: Vec::new(),
                    defender,
                    bands: Vec::new(),
                    attacker_defenders: Vec::new(),
                },
            )
        } else {
            submit(
                &mut engine,
                &mut id,
                defender,
                MagicCommand::DeclareBlockers { blocks: Vec::new() },
            )
        };
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }
    let host = object(&engine, "Generic Discard Host", ZoneKind::Battlefield);
    let command = MagicCommand::DeclareAttackers {
        attackers: vec![host],
        defender: A,
        bands: Vec::new(),
        attacker_defenders: Vec::new(),
    };
    let result = issue(&mut engine, &mut id, B, &command);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    views(&engine, "captured attacker");
    for _ in 0..2 {
        let result = pass(&mut engine, &mut id);
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }
    views(&engine, "counter then source sacrifice");
    assert_eq!(region(&engine, A, ZoneKind::Graveyard).len(), 1);
    for _ in 0..2 {
        let result = pass(&mut engine, &mut id);
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }
    views(&engine, "sacrifice draw resolved");
    assert_eq!(region(&engine, A, ZoneKind::Hand).len(), 3);
}

fn death_discard() {
    let mut engine = fixture(DEATH, true, 0);
    let mut id = 1;
    views(&engine, "death initial");
    let host = object(&engine, "Generic Discard Host", ZoneKind::Battlefield);
    let removal = object(&engine, "Generic Wire Host Removal", ZoneKind::Hand);
    let result = issue(
        &mut engine,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: removal },
    );
    let MagicOutcome::Suspended(targets) = result else {
        panic!("{result:?}");
    };
    let command = targets
        .choose_single(vizier_magic_wire::Target::Object(host))
        .unwrap();
    let result = issue(&mut engine, &mut id, A, &command);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    pass(&mut engine, &mut id);
    pass(&mut engine, &mut id);
    views(&engine, "death trigger targets");
    let decision = engine.pending_target_decision().unwrap();
    let command = decision
        .choose_single(vizier_magic_wire::Target::Player(B))
        .unwrap();
    let result = issue(&mut engine, &mut id, A, &command);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    views(&engine, "departed source death trigger");
    pass(&mut engine, &mut id);
    pass(&mut engine, &mut id);
    let decision = engine
        .pending_object_group_decision()
        .expect("short hand discard");
    views(&engine, "target player's private discard");
    let command = decision.choose(decision.candidates.clone()).unwrap();
    let result = issue(&mut engine, &mut id, B, &command);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    views(&engine, "targeted discard resolved");
    assert_eq!(region(&engine, B, ZoneKind::Hand).len(), 0);
    assert_eq!(region(&engine, B, ZoneKind::Graveyard).len(), 2);
}
