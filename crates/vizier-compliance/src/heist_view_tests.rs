//! A heisted card is exiled face down: only the player who heisted knows it.
use vizier_magic::state::ZoneKind;

use crate::{CaseCategory, CasePackCompiler, ExecutionPath};

#[test]
fn an_opponent_does_not_learn_the_heisted_card() {
    let compiler =
        CasePackCompiler::for_oracle_sources(include_str!("testdata/heist.jsonl")).unwrap();
    let source = include_str!(
        "../../../compliance/cases/foundation/flow53/heist-exiles-a-nonland-card-face-down-to-cast-with-any-mana.mtg"
    );
    let parsed = crate::parse_input(source, "heist view").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    // The heist and its choice; the cast of the card would show it.
    input.actions.truncate(2);
    let bear = pack
        .id_for_oracle("14c8f55d-d177-4c25-a931-ebeb9e6062a0")
        .unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
        let executed = crate::execute_fixture_with_path(fixture, &input, path).unwrap();
        assert_eq!(executed.report.category, CaseCategory::Legal);
        let players = executed.fixture.players.clone();
        let exile = |viewer: &str| {
            executed
                .fixture
                .engine
                .project(players[viewer])
                .zones
                .into_iter()
                .find(|zone| zone.kind == ZoneKind::Exile)
                .unwrap()
        };
        let (mine, theirs) = (exile("A"), exile("B"));
        assert_eq!((mine.count, theirs.count), (1, 1), "{path:?}");
        assert!(mine.cards.iter().any(|card| card.definition == bear));
        assert!(theirs.cards.iter().all(|card| card.definition != bear));
    }
}
