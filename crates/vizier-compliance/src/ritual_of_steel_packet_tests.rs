use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, parse_input,
};
use vizier_magic::state::{StepKind, ZoneKind};
use vizier_magic::{CardPack, ExecutionMode};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const CASE: &str = include_str!("../../../compliance/cases/sets/MIR/ritual-of-steel.mtg");
const DEPARTURE: &str = include_str!(
    "../../../compliance/cases/foundation/07-turn/aura-entry-draw-survives-source-departure.mtg"
);

fn pack() -> CardPack {
    static PACK: std::sync::OnceLock<CardPack> = std::sync::OnceLock::new();
    PACK.get_or_init(|| {
        let parsed = parse_input(CASE, "ritual-of-steel.mtg").unwrap();
        CasePackCompiler::new()
            .unwrap()
            .compile_fixture_with_candidates(&parsed, &["Ritual of Steel".to_owned()])
            .unwrap()
    })
    .clone()
}

fn run(source: &str, count: usize) -> ExecutedFixture {
    let mut parsed = parse_input(source, "ritual-of-steel.mtg").unwrap();
    parsed.actions.truncate(count);
    let pack = if parsed.definitions.is_empty() {
        pack()
    } else {
        static DEPARTURE_PACK: std::sync::OnceLock<CardPack> = std::sync::OnceLock::new();
        DEPARTURE_PACK
            .get_or_init(|| {
                CasePackCompiler::new()
                    .unwrap()
                    .compile_fixture_with_candidates(&parsed, &[])
                    .unwrap()
            })
            .clone()
    };
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut fixture = build_fixture(&input, pack).unwrap();
    fixture.engine.set_execution_mode(ExecutionMode::Checked);
    let executed = execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}",
        executed.report
    );
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    assert!(
        executed
            .report
            .outcomes
            .iter()
            .all(|outcome| { outcome.result() == proto::ActionResult::Committed })
    );
    assert!(executed.report.replay_checked);
    executed
}

fn stats(executed: &ExecutedFixture, alias: &str, expected: (i64, i64)) {
    let current = executed
        .fixture
        .engine
        .current_characteristics(executed.fixture.objects[alias])
        .unwrap();
    assert_eq!(
        (
            current.power.unwrap().get(),
            current.toughness.unwrap().get()
        ),
        expected
    );
}

fn drawn(executed: &ExecutedFixture, player: &str, expected: i64) {
    let current = executed
        .fixture
        .engine
        .state()
        .active_instance()
        .players
        .get(&executed.fixture.players[player])
        .unwrap();
    assert_eq!(current.turn_usage.cards_drawn.get(), expected);
}

fn zone(executed: &ExecutedFixture, alias: &str, expected: ZoneKind) {
    let engine = &executed.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &executed.lineages);
    let object = engine.state().objects().get(aliases[alias]).unwrap();
    assert_eq!(
        engine
            .state()
            .active_instance()
            .regions
            .get(object.location.region)
            .unwrap()
            .kind,
        expected
    );
}

fn upkeep(executed: &ExecutedFixture, player: &str, stack_size: usize) {
    let view = executed
        .fixture
        .engine
        .project(executed.fixture.players["A"]);
    assert_eq!(
        view.turn.active_player,
        Some(executed.fixture.players[player])
    );
    assert_eq!(view.turn.step, Some(StepKind::Upkeep));
    assert_eq!(view.stack.len(), stack_size);
}

pub(crate) fn entry_bonus_precedes_the_next_turns_draw() {
    // Auto-resolution settles the Aura and its entry trigger; advancing into
    // the next upkeep puts the delayed draw on the stack before it resolves.
    for count in [1, 3, 5] {
        let executed = run(CASE, count);
        drawn(&executed, "A", 0);
        drawn(&executed, "B", 0);
        zone(&executed, "draw_card", ZoneKind::Library);
        zone(&executed, "reserve", ZoneKind::Library);
        stats(&executed, "enchanted", (2, 4));
        stats(&executed, "other", (2, 2));
        if count == 5 {
            upkeep(&executed, "B", 1);
        }
    }
}

pub(crate) fn draw_occurs_once_and_bonus_persists_into_later_turns() {
    let executed = run(CASE, usize::MAX);
    drawn(&executed, "A", 1);
    zone(&executed, "draw_card", ZoneKind::Hand);
    let next_upkeep = CASE.trim_end().strip_suffix('}').unwrap().to_owned()
        + "\n  checkpoint;\n  B attack [] at A;\n  B pass priority;\n  A pass priority;\n  B pass priority;\n  A pass priority;\n}\n";
    let executed = run(&next_upkeep, usize::MAX);
    upkeep(&executed, "A", 0);
    drawn(&executed, "A", 0);
    zone(&executed, "draw_card", ZoneKind::Hand);
    zone(&executed, "reserve", ZoneKind::Library);
    zone(&executed, "ritual", ZoneKind::Battlefield);
    stats(&executed, "enchanted", (2, 4));
}

pub(crate) fn departure_before_entry_trigger_resolution_preserves_the_draw() {
    let executed = run(DEPARTURE, 3);
    zone(&executed, "aura", ZoneKind::Battlefield);
    stats(&executed, "host", (2, 4));
    assert_eq!(
        executed
            .fixture
            .engine
            .project(executed.fixture.players["A"])
            .stack
            .len(),
        1
    );
    let executed = run(DEPARTURE, 4);
    zone(&executed, "aura", ZoneKind::Graveyard);
    stats(&executed, "host", (2, 2));
    drawn(&executed, "A", 0);
    zone(&executed, "draw_card", ZoneKind::Library);
    let executed = run(DEPARTURE, usize::MAX);
    zone(&executed, "aura", ZoneKind::Graveyard);
    stats(&executed, "host", (2, 2));
    upkeep(&executed, "B", 0);
    drawn(&executed, "A", 1);
    drawn(&executed, "B", 0);
    zone(&executed, "draw_card", ZoneKind::Hand);
    zone(&executed, "reserve", ZoneKind::Library);
}
