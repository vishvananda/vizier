//! Cards whose whole text is looking or revealing. No script fact reads what
//! one player sees, so these tests compare the views: with the source on the
//! battlefield, without it, and after it leaves. Each test names the set case
//! that stands beside it.

use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, parse_input,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_magic::{MagicEngine, ViewerProjection, VisiblePermanentDefinition, state::ZoneKind};

const SEATS: [&str; 3] = ["A", "B", "C"];

fn run(state: &str, actions: &str) -> ExecutedFixture {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Field of Dreams",
            "Lens of Clarity",
            "Keeper of the Lens",
            "Glacial Stalker",
            "Naturalize",
            "Forest",
            "Island",
            "Mountain",
        ])
        .expect("printed looking and revealing cards")
    });
    let source = format!(
        "compliance = 3; id = \"test.look\"; case = \"what each player sees\"; \
         rules = \"mcr-2026-08-07\"; oracle = \"oracle-2026-08-22\"; \
         defaults = isolated_action_v3; tags = [\"set:TST\"]; covers = [\"401.5\"]; \
         state {{ {state} }} actions {{ {actions} }}"
    );
    let parsed = parse_input(&source, "look-and-reveal.mtg").expect("parse");
    let pack = compiler.compile_fixture(&parsed).expect("compile");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let fixture = build_fixture(&input, pack).expect("fixture");
    let executed = execute_fixture(fixture, &input).expect("execute and replay");
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}",
        executed.report
    );
    executed
}

fn library_cards(engine: &MagicEngine, viewer: PlayerId, owner: PlayerId) -> Vec<ObjectId> {
    let mut projection = ViewerProjection::new(viewer, 1);
    engine
        .project_with(&mut projection)
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(owner))
        .expect("library")
        .cards
        .iter()
        .map(|card| projection.resolve(card.handle).expect("known card"))
        .collect()
}

/// `true` when `viewer` sees the card behind the face-down permanent.
fn sees_face(engine: &MagicEngine, viewer: PlayerId, object: ObjectId) -> bool {
    let mut projection = ViewerProjection::new(viewer, 1);
    let view = engine.project_with(&mut projection);
    let permanent = view
        .battlefield
        .iter()
        .find(|permanent| projection.resolve(permanent.handle) == Some(object))
        .expect("face-down permanent");
    permanent.definition != VisiblePermanentDefinition::FaceDown
}

const LIBRARIES: &str = "player C { life = 20; } mana A = { green: 1, colorless: 1 }; \
    zone A.library bottom_to_top { card \"Forest\" as $a_low; card \"Island\" as $a_top; } \
    zone B.library bottom_to_top { card \"Forest\" as $b_low; card \"Mountain\" as $b_top; } \
    zone C.library bottom_to_top { card \"Forest\" as $c_low; card \"Island\" as $c_top; } \
    card \"Naturalize\" as $naturalize { owner = A; zone = hand; }";

const LEAVE: &str = "A cast $naturalize targeting $source;";

/// Who sees which library top: `shown(viewer, owner)`.
fn assert_tops(executed: &ExecutedFixture, shown: impl Fn(&str, &str) -> bool, what: &str) {
    for viewer in SEATS {
        for owner in SEATS {
            let seen = library_cards(
                &executed.fixture.engine,
                executed.fixture.players[viewer],
                executed.fixture.players[owner],
            );
            let expected = if shown(viewer, owner) {
                vec![executed.fixture.objects[&format!("{}_top", owner.to_lowercase())]]
            } else {
                Vec::new()
            };
            assert_eq!(
                seen, expected,
                "{what}: viewer {viewer}, library of {owner}"
            );
        }
    }
}

fn source_card(name: &str) -> String {
    format!("card \"{name}\" as $source {{ owner = A; controller = A; zone = battlefield; }}")
}

/// Set case beside this test: `sets/LEG/field-of-dreams.mtg`.
#[test]
fn field_of_dreams_shows_each_library_top_to_every_player_only_while_present() {
    let present = format!("{LIBRARIES} {}", source_card("Field of Dreams"));
    assert_tops(&run(&present, "A pass priority;"), |_, _| true, "present");
    assert_tops(&run(LIBRARIES, "A pass priority;"), |_, _| false, "absent");
    assert_tops(&run(&present, LEAVE), |_, _| false, "left");
}

const FACE_DOWN: &str = "player C { life = 20; } \
    turn { number = 2; active = B; phase = precombat_main; step = none; } \
    priority { holder = B; started_with = B; passed = []; } \
    mana A = { green: 1, colorless: 1 }; mana B = { colorless: 3 }; \
    card \"Glacial Stalker\" as $hidden { owner = B; zone = hand; } \
    card \"Naturalize\" as $naturalize { owner = A; zone = hand; }";

const HIDE: &str = "B activate $hidden ability printed 1; B pass priority; C pass priority;";

/// A and the controller of the creature see it; C never does.
fn assert_faces(executed: &ExecutedFixture, a_sees: bool, what: &str) {
    let aliases = crate::observe::live_aliases(&executed.fixture.engine, &executed.lineages);
    for (viewer, expected) in [("A", a_sees), ("B", true), ("C", false)] {
        assert_eq!(
            sees_face(
                &executed.fixture.engine,
                executed.fixture.players[viewer],
                aliases["hidden"],
            ),
            expected,
            "{what}: viewer {viewer}"
        );
    }
}

fn assert_face_down_permission(name: &str) {
    let present = format!("{FACE_DOWN} {}", source_card(name));
    assert_faces(&run(&present, HIDE), true, "present");
    assert_faces(&run(FACE_DOWN, HIDE), false, "absent");
    assert_faces(&run(&present, &format!("{HIDE} {LEAVE}")), false, "left");
}

/// Set case beside this test: `sets/KTK/lens-of-clarity.mtg`.
#[test]
fn lens_of_clarity_shows_its_controller_alone_the_own_top_and_face_down_creatures() {
    let present = format!("{LIBRARIES} {}", source_card("Lens of Clarity"));
    assert_tops(
        &run(&present, "A pass priority;"),
        |viewer, owner| viewer == "A" && owner == "A",
        "present",
    );
    assert_tops(&run(LIBRARIES, "A pass priority;"), |_, _| false, "absent");
    assert_tops(&run(&present, LEAVE), |_, _| false, "left");
    assert_face_down_permission("Lens of Clarity");
}

/// Set case beside this test: `sets/DTK/keeper-of-the-lens.mtg`.
#[test]
fn keeper_of_the_lens_shows_its_controller_alone_face_down_creatures() {
    assert_face_down_permission("Keeper of the Lens");
    let present = format!("{LIBRARIES} {}", source_card("Keeper of the Lens"));
    assert_tops(
        &run(&present, "A pass priority;"),
        |_, _| false,
        "no library",
    );
}
