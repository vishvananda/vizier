use super::*;
use std::fmt::Write;
use vizier_content_magic::{
    AbilityAst, CardCompilerInput, DurationPlayer, EffectSpec, ScheduleBoundaryKind, ScheduleStep,
    StructuredAbility,
};
use vizier_core::PlayerId;
use vizier_magic::state::StepKind;
use vizier_magic::{CardPack, ExecutionMode, MagicCommand, MagicEngine};

const STEPS: [(StepKind, ScheduleStep, &str); 3] = [
    (StepKind::Draw, ScheduleStep::Draw, "draw"),
    (
        StepKind::EndOfCombat,
        ScheduleStep::EndOfCombat,
        "end of combat",
    ),
    (StepKind::End, ScheduleStep::End, "end"),
];

fn pack() -> CardPack {
    static PACK: std::sync::OnceLock<CardPack> = std::sync::OnceLock::new();
    PACK.get_or_init(|| {
        let ruleset = vizier_content_magic::default_ruleset().unwrap();
        let seed = crate::oracle_fixture_compiler().compile_json_line(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000646","name":"Generic Schedule","layout":"normal","type_line":"Artifact","oracle_text":"{0}: This artifact deals 1 damage to any target. Destroy this artifact at the beginning of the next end step."}"#,
            &ruleset,
        ).unwrap();
        let mut cards = Vec::new();
        for (index, (_, step, words)) in STEPS.into_iter().enumerate() {
            for scope in ["the", "your"] {
                let source = serde_json::from_value(serde_json::json!({
                    "oracle_id": format!("00000000-0000-4000-8000-{:012}", 640 + index * 2 + usize::from(scope == "your")),
                    "name": format!("Schedule {scope} {words}"), "layout": "normal", "type_line": "Artifact",
                })).unwrap();
                let mut ast = seed.abilities[0].ast.clone();
                let AbilityAst::ActivatedEffects { effects, .. } = &mut ast else {
                    panic!("scheduled activation seed");
                };
                // Build the structured companion explicitly. The Oracle seed
                // provides the activation cost and any-target declaration.
                *effects = vec![
                    EffectSpec::Primitive(vizier_content_magic::EffectPrimitive::DealDamage {
                        kind: (),
                        amount: vizier_content_magic::NumberExpr::Constant(1),
                        recipient: vizier_content_magic::EffectRecipient::Target,
                    }),
                    EffectSpec::ScheduleEffect {
                        boundary: ScheduleBoundaryKind {
                            step,
                            player: (scope == "your").then_some(DurationPlayer::EffectController),
                        },
                        unless_paid: None,
                        effect: vizier_content_magic::ScheduledPayload::CapturedObject {
                            subject: vizier_content_magic::EffectRecipient::Source,
                            action: vizier_content_magic::ScheduledObjectAction::Destroy { condition: None },
                        },
                    },
                ];
                cards.push(CardCompilerInput::Structured {
                    source,
                    abilities: vec![StructuredAbility { face_index: 0, ordinal: 0, ast }],
                }.compile(&ruleset).unwrap());
            }
        }
        let compiled = vizier_content_magic::compile_catalog(&ruleset, cards, None, vizier_content_magic::CatalogRulesTextPolicy::RequireComplete).unwrap();
        CardPack::from_compiled_catalog(compiled.catalog, compiled.ruleset, compiled.canonical_hash).unwrap()
    }).clone()
}

fn fixture() -> (crate::BuiltFixture, Driver, Vec<proto::Action>) {
    let mut placements = String::new();
    let mut activations = String::new();
    for (index, (_, _, step)) in STEPS.into_iter().enumerate() {
        for (scope_index, scope) in ["the", "your"].into_iter().enumerate() {
            let index = index * 2 + scope_index;
            writeln!(placements, "card \"Schedule {scope} {step}\" as $source{index} {{ owner = A; controller = A; zone = battlefield; }}").unwrap();
            writeln!(
                activations,
                "A activate $source{index} ability printed 1 targeting B;"
            )
            .unwrap();
        }
    }
    let source = format!(
        r#"
compliance = 3;
id = "foundation.effects.schedule_scope";
case = "The scheduled step and its player are independent";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
state {{
  turn {{ number = 2; active = B; phase = beginning; step = upkeep; upcoming = [A, B]; }}
  priority {{ holder = A; started_with = A; passed = []; }}
  {placements}
  card "Schedule the draw" as $draw_a {{ owner = A; zone = library; }}
  card "Schedule the draw" as $draw_b {{ owner = B; zone = library; }}
}}
actions {{ {activations} }}
"#
    );
    let pack = pack();
    let input =
        elaborate_input(parse_input(&source, "schedule-scope.mtg").unwrap(), &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let lineages = fixture
        .objects
        .iter()
        .map(|(alias, object)| {
            (
                alias.clone(),
                fixture
                    .engine
                    .state()
                    .objects()
                    .get(*object)
                    .unwrap()
                    .provenance
                    .lineage,
            )
        })
        .collect();
    let driver = Driver::new(fixture.players.clone(), lineages);
    (fixture, driver, input.actions)
}

fn advance_to(engine: &mut MagicEngine, driver: &mut Driver, player: PlayerId, step: StepKind) {
    for _ in 0..128 {
        let flow = engine.state().active_flow_context().unwrap().flow();
        let holder = match flow.priority {
            vizier_magic::state::PriorityState::Window { holder, .. } => Some(holder),
            _ => None,
        };
        if flow.turn.player == vizier_magic::state::TurnPlayer::Active(player)
            && flow.turn.step == Some(step)
            && holder.is_some()
        {
            return;
        }
        let (actor, command) = if let Some(holder) = holder {
            (holder, MagicCommand::PassPriority)
        } else {
            let vizier_magic::state::TurnPlayer::Active(active) = flow.turn.player else {
                panic!("live turn player");
            };
            let defender = engine
                .players()
                .iter()
                .copied()
                .find(|other| *other != active)
                .unwrap();
            match flow.turn.step {
                Some(StepKind::DeclareAttackers) => (
                    active,
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: Vec::new(),
                        defender,
                        bands: Vec::new(),
                    },
                ),
                Some(StepKind::DeclareBlockers) => (
                    defender,
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ),
                value => panic!("unexpected scheduling input: {value:?}"),
            }
        };
        assert!(matches!(
            driver.submit_new(engine, actor, command).expect("submit"),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("did not reach {player:?} {step:?}");
}

fn restore(engine: &mut MagicEngine) {
    let bytes = vizier_magic_wire::encode_checkpoint_bytes(engine);
    let restored =
        vizier_magic_wire::decode_checkpoint_bytes(&bytes, engine.card_pack().clone()).unwrap();
    assert_eq!(restored.state(), engine.state());
    assert_eq!(restored.batches(), engine.batches());
    *engine = restored;
}

fn run(mode: ExecutionMode, checkpoint: bool) -> MagicEngine {
    let (mut fixture, mut driver, activations) = fixture();
    let a = fixture.players["A"];
    let b = fixture.players["B"];
    let engine = &mut fixture.engine;
    engine.set_execution_mode(mode);
    for activation in activations {
        let flow = engine.state().active_flow_context().unwrap().flow();
        let vizier_magic::state::PriorityState::Window { holder, .. } = flow.priority else {
            panic!("activation priority");
        };
        if holder != a {
            assert!(matches!(
                driver
                    .submit_new(engine, holder, MagicCommand::PassPriority)
                    .expect("submit"),
                MagicOutcome::Committed(_)
            ));
        }
        assert!(matches!(
            driver.execute(engine, &activation, None).unwrap(),
            ActionStatus::Committed
        ));
    }
    driver.settle_stack(engine).unwrap();
    assert_eq!(engine.project(a).battlefield.len(), 6);
    if checkpoint {
        restore(engine);
        engine.set_execution_mode(mode);
    }

    let mut destroyed = std::collections::BTreeSet::new();
    for (player, scope) in [(b, "the"), (a, "your")] {
        for (step, _, words) in STEPS {
            advance_to(engine, &mut driver, player, step);
            assert_eq!(engine.project(a).stack.len(), 1, "{scope} {words}");
            driver.settle_stack(engine).unwrap();
            destroyed.insert(
                engine
                    .card_pack()
                    .id_for_name(&format!("Schedule {scope} {words}"))
                    .unwrap(),
            );
            let view = engine.project(a);
            let owner = view.players.iter().find(|player| player.id == a).unwrap();
            assert_eq!(
                owner
                    .graveyard
                    .iter()
                    .copied()
                    .collect::<std::collections::BTreeSet<_>>(),
                destroyed
            );
            assert_eq!(view.battlefield.len(), 6 - destroyed.len());
            assert_eq!(
                view.players
                    .iter()
                    .find(|player| player.id == b)
                    .unwrap()
                    .life,
                14
            );
        }
        if checkpoint && player == b {
            restore(engine);
            engine.set_execution_mode(mode);
        }
    }
    fixture.engine
}

#[test]
fn scheduled_step_scope_survives_other_player_turns_and_restore() {
    crate::ritual_of_steel_packet_tests::entry_bonus_precedes_the_next_turns_draw();
    // Source-only payloads are independent. Share turn advancement in one match
    // per mode, while checking the trigger and exact graveyard at each boundary.
    let reference = run(ExecutionMode::Production, false);
    let record = reference.serialization_record();
    for (mode, checkpoint) in [
        (ExecutionMode::Production, true),
        (ExecutionMode::Checked, false),
        (ExecutionMode::Checked, true),
    ] {
        let actual = run(mode, checkpoint);
        assert_eq!(
            actual.serialization_record().initial_state,
            record.initial_state
        );
        assert_eq!(actual.state(), reference.state());
        assert_eq!(actual.batches(), reference.batches());
    }
    // Every mode has the identical complete replay input and result. Replay
    // that trace once rather than rebuilding the same history four times.
    assert_eq!(
        MagicEngine::production_replay(record.initial_state, reference.batches()).unwrap(),
        *reference.state()
    );
}
