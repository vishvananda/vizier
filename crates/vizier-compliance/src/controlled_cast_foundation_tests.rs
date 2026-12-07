//! Witness the full cast and refusal through native and independent recipient replay.

use vizier_core::ActorId;
use vizier_magic::{
    CommandOrigin, CommandRejection, MagicCommand, MagicCommandMeta, MagicOutcome,
    VariableSelection,
};

use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, PlayerViewSession, build_fixture,
    elaborate_input, execute_fixture_with_path, observe, parse_input, serialize_observation,
};

const CAST: &str = include_str!(
    "../../../compliance/cases/foundation/02-casting/controlled-cast-retries-oversized-x.mtg"
);

#[test]
fn controlled_cast_reverses_unaffordable_x_through_both_paths() {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Word of Command",
        "Fireball",
        "Mountain",
        "Swamp",
        "Wastes",
    ])
    .unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        CAST,
        include_str!(
            "../../../compliance/cases/foundation/02-casting/controlled-cast-retries-oversized-x.check"
        ),
    );

    let (reversed, _) = CAST
        .split_once("  A choose for $fireball choice 0 = 1;")
        .unwrap();
    let repeated = format!("{reversed}  A choose for $fireball choice 0 = 3;\n}}\n");
    let parsed = parse_input(&repeated, "repeat-unaffordable-x.mtg").unwrap();
    let pack = compiler.compile(&parsed.definitions).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let mut executed = execute_fixture_with_path(fixture.clone(), &input, path).unwrap();
        assert_eq!(executed.report.category, CaseCategory::Illegal);
        let observation = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
        for land in ["mountain", "wastes"] {
            assert!(
                observation
                    .lines()
                    .any(|line| line == format!("${land}.tapped = false;"))
            );
        }

        let engine = &mut executed.fixture.engine;
        let pending = engine.pending_variable_decision().unwrap();
        let command = MagicCommand::ChooseVariables {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            variables: vec![VariableSelection {
                variable: pending.variables[0].id,
                value: 3_i64.into(),
            }],
        };
        let before = engine.serialization_record();
        let outcome = match path {
            ExecutionPath::Native => {
                let meta = MagicCommandMeta {
                    match_id: engine.match_id(),
                    command_id: engine.pending_command_id().unwrap(),
                    actor: ActorId(100 + u64::from(pending.authority.0)),
                    player: pending.player,
                    base_revision: engine.state().revision(),
                    origin: CommandOrigin::Player,
                };
                engine.submit(meta, command)
            }
            ExecutionPath::PlayerView => PlayerViewSession::new(engine)
                .unwrap()
                .answer(engine, pending.authority, pending.player, command)
                .unwrap(),
        };
        assert!(matches!(
            outcome,
            MagicOutcome::Rejected(CommandRejection::IllegalVariableDecision)
        ));
        assert_eq!(engine.serialization_record(), before);
    }
}
