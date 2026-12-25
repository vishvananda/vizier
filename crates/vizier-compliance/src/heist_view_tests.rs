//! A heisted card is exiled face down: only the player who heisted knows it.
use vizier_core::{ActorId, ClientCommandId};
use vizier_magic::state::ZoneKind;
use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome};

use crate::{CaseCategory, CasePackCompiler, ExecutionPath};

const CASE: &str = include_str!(
    "../../../compliance/cases/foundation/flow53/heist-exiles-a-nonland-card-face-down-to-cast-with-any-mana.mtg"
);

#[test]
fn an_opponent_does_not_learn_the_heisted_card() {
    let compiler =
        CasePackCompiler::for_oracle_sources(include_str!("testdata/heist.jsonl")).unwrap();
    let parsed = crate::parse_input(CASE, "heist view").unwrap();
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

/// The drawn cards are offered in an order that says nothing about where they
/// are in the library (rule 401.2).
#[test]
fn the_offer_does_not_tell_the_order_of_the_library() {
    let compiler =
        CasePackCompiler::for_oracle_sources(include_str!("testdata/heist.jsonl")).unwrap();
    let start = CASE.find("  zone B.library").unwrap();
    let end = start + CASE[start..].find('\n').unwrap();
    let card = |id: &str, name: &str| format!("card oracle \"{id}\" as ${name}; ");
    let bear = card("14c8f55d-d177-4c25-a931-ebeb9e6062a0", "bear");
    let shock = card("a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d", "shock");
    let other = card("8f39065f-0b29-43ec-94bd-73027ce7f0cb", "other");
    let offered = |library: [&String; 3]| {
        let zone = format!(
            "  zone B.library bottom_to_top {{ {}{}{}}}",
            library[0], library[1], library[2]
        );
        let source = format!("{}{zone}{}", &CASE[..start], &CASE[end..])
            .replace("A cast $card choosing", "A cast $card hold choosing");
        let parsed = crate::parse_input(&source, "heist offer").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let mut input = crate::elaborate_input(parsed, &pack).unwrap();
        // Only the cast; the passes below resolve it up to the choice.
        input.actions.truncate(1);
        let fixture = crate::build_fixture(&input, pack).unwrap();
        let executed =
            crate::execute_fixture_with_path(fixture, &input, ExecutionPath::Native).unwrap();
        let mine = executed.fixture.players["A"];
        let mut engine = executed.fixture.engine;
        for _ in 0..2 {
            let player = engine.project(mine).priority.holder.expect("priority");
            let revision = engine.state().revision();
            let outcome = engine.submit(
                MagicCommandMeta {
                    match_id: engine.match_id(),
                    command_id: ClientCommandId(20_000 + revision.0),
                    actor: ActorId(u64::from(player.0)),
                    player,
                    base_revision: revision,
                    origin: CommandOrigin::Player,
                },
                MagicCommand::PassPriority,
            );
            assert!(!matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
        }
        let view = engine.project(mine);
        let choice = view.object_group.expect("the pick among the drawn cards");
        let cards: Vec<_> = view.zones.iter().flat_map(|zone| &zone.cards).collect();
        choice
            .candidates
            .iter()
            .map(|handle| {
                cards
                    .iter()
                    .find(|card| card.handle == *handle)
                    .expect("an offered card is shown")
                    .definition
            })
            .collect::<Vec<_>>()
    };
    let first = offered([&bear, &shock, &other]);
    assert_eq!(first.len(), 3);
    assert_eq!(first, offered([&other, &shock, &bear]));
    assert_eq!(first, offered([&shock, &other, &bear]));
}
