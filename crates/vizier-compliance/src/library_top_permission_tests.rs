//! Private projections are checked directly: the portable .check vocabulary
//! observes authoritative zones, while these tests exercise recipient access.
use crate::{CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input};
use vizier_core::{ObjectId, PlayerId};
use vizier_magic::{MagicEngine, ViewerProjection, state::ZoneKind};

const FOUNDATION: [&str; 5] = [
    include_str!("../../../compliance/cases/foundation/05-effects/library-top-look.mtg"),
    include_str!("../../../compliance/cases/foundation/05-effects/library-top-look-control.mtg"),
    include_str!("../../../compliance/cases/foundation/05-effects/library-top-look-near-miss.mtg"),
    include_str!(
        "../../../compliance/cases/foundation/05-effects/library-top-look-changing-top.mtg"
    ),
    include_str!("../../../compliance/cases/foundation/05-effects/library-top-look-empty.mtg"),
];

fn visible(engine: &MagicEngine, viewer: PlayerId, owner: PlayerId) -> Vec<ObjectId> {
    let mut projection = ViewerProjection::new(viewer, 1);
    let view = engine.project_with(&mut projection);
    view.zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(owner))
        .expect("library")
        .cards
        .iter()
        .map(|card| projection.resolve(card.handle).expect("handle"))
        .collect()
}

pub(crate) fn foundation_cases_prove_private_current_top_access_and_its_near_miss() {
    let compiler = CasePackCompiler::new().expect("compiler");
    for (index, source) in FOUNDATION.into_iter().enumerate() {
        let parsed = parse_input(source, "library-top.mtg").expect("parse");
        let pack = compiler.compile_fixture(&parsed).expect("compile");
        let input = elaborate_input(parsed, &pack).expect("elaborate");
        let fixture = build_fixture(&input, pack).expect("fixture");
        let a = fixture.players["A"];
        let b = fixture.players["B"];
        let expected_initial = if index == 2 || index == 4 {
            vec![]
        } else {
            vec![fixture.objects["top"]]
        };
        assert_eq!(
            visible(&fixture.engine, a, a),
            expected_initial,
            "initial case {index}"
        );
        assert!(visible(&fixture.engine, b, a).is_empty());
        assert!(visible(&fixture.engine, a, b).is_empty());
        assert!(visible(&fixture.engine, b, b).is_empty());
        let bottom = fixture.objects.get("bottom").copied();
        let executed = execute_fixture(fixture, &input).expect("execute and replay");
        let expected = if index == 3 {
            vec![bottom.expect("bottom")]
        } else {
            expected_initial
        };
        assert_eq!(
            visible(&executed.fixture.engine, a, a),
            expected,
            "final case {index}"
        );
        assert!(visible(&executed.fixture.engine, b, a).is_empty());
    }
}
