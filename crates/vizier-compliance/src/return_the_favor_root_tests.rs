//! A root at the first wait of Return the Favor goes on as the game does.
use vizier_core::{Hash256, PlayerId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::{
    HypotheticalPosition, MagicEngine, PlayerView, SemanticLocation, SemanticRegionHandle,
    SimulationTransition, ViewerProjection,
};

const CASE: &str =
    include_str!("../../../compliance/cases/foundation/06-stack/return-the-favor-checkpoint.mtg");

fn view_of(engine: &MagicEngine, viewer: PlayerId) -> (ViewerProjection, PlayerView) {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(viewer, 1);
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    (projection, view)
}

/// The game after the first `actions` actions of the case.
fn game(actions: usize) -> MagicEngine {
    let parsed = crate::parse_input(CASE, "return the favor").unwrap();
    let pack = crate::CasePackCompiler::new()
        .unwrap()
        .compile_fixture(&parsed)
        .unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    input.actions.truncate(actions);
    let fixture = crate::build_fixture(&input, pack).unwrap();
    crate::execute_fixture(fixture, &input)
        .unwrap()
        .fixture
        .engine
}

/// The graph without the numbers of its handles. A continued root keeps the
/// numbers of its first view, and a new view of the game numbers again.
fn unnumbered(graph: &impl std::fmt::Debug) -> String {
    let dump = format!("{graph:?}");
    let mut parts = dump.split("AnalysisHandle(");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out.push_str("AnalysisHandle(");
        out.push_str(part.trim_start_matches(|digit: char| digit.is_ascii_digit()));
    }
    out
}

/// The positions that one answer to `position` gives.
fn answers(position: &HypotheticalPosition) -> Vec<HypotheticalPosition> {
    position
        .legal_actions(1024)
        .unwrap()
        .actions
        .iter()
        .filter_map(
            |action| match position.fork_after(action, 1_000_000).unwrap() {
                SimulationTransition::Complete { position, .. } => Some(position),
                _ => None,
            },
        )
        .collect()
}

#[test]
fn both_new_targets_chosen_in_a_root_give_the_position_of_the_game() {
    let viewer = PlayerId(1);
    // Return the Favor resolves and its copy asks for a target.
    let waiting = game(4);
    let (projection, view) = view_of(&waiting, viewer);
    let graph = view.recipient().graph();
    let hypothesis =
        crate::recipient_root_case_audit::known_hypothesis(&waiting, &view, &projection).unwrap();
    let root = HypotheticalPosition::from_recipient_graph(
        waiting.card_pack().clone(),
        graph,
        &hypothesis,
        [0x85; 32],
    )
    .expect("root at the copy wait");

    // The game takes the target of the copy and then the new target.
    let after = game(7);
    let (_, after_view) = view_of(&after, viewer);
    let expected = unnumbered(after_view.recipient().graph());
    let same = answers(&root)
        .iter()
        .flat_map(answers)
        .filter(|position| unnumbered(&position.recipient_graph(viewer).unwrap()) == expected)
        .count();
    assert_eq!(same, 1);
}
