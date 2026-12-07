//! Portable checks observe zones; recipient projections prove private inspection.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_magic::{
    MagicEngine, ViewerProjection,
    state::{MagicEventKind, VisibilityScope, ZoneKind},
};

const PEEK: &str = include_str!("../../../compliance/cases/sets/ODY/peek.mtg");
const FOUNDATION: &str = include_str!(
    "../../../compliance/cases/foundation/05-effects/hand-inspection-then-controller-draw.mtg"
);

fn visible_hand(engine: &MagicEngine, viewer: PlayerId, owner: PlayerId) -> Vec<ObjectId> {
    let mut projection = ViewerProjection::new(viewer, 1);
    let view = engine.project_with(&mut projection);
    view.zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(owner))
        .expect("hand")
        .cards
        .iter()
        .map(|card| projection.resolve(card.handle).expect("handle"))
        .collect()
}

pub(crate) fn peek_inspects_its_target_privately_then_draws_for_its_controller() {
    let compiler = CasePackCompiler::for_named_cards(&["Peek", "Island"]).expect("compiler");
    for (self_target, empty_hand) in [(false, false), (false, true), (true, false)] {
        let source = if self_target {
            PEEK.replace("[B]", "[A]")
        } else {
            PEEK.to_owned()
        };
        let source = if empty_hand {
            source.replace(
                "zone = hand; }\n  zone A.library",
                "zone = graveyard; }\n  zone A.library",
            )
        } else {
            source
        };
        let source = source.replace("  zone A.library", "  card \"Island\" as $own_secret { owner = A; controller = A; zone = hand; }\n  zone A.library");
        let parsed = parse_input(&source, "peek.mtg").expect("parse");
        let pack = compiler
            .compile_fixture(&parsed)
            .expect("compile Oracle Peek");
        let input = elaborate_input(parsed, &pack).expect("elaborate");
        let fixture = build_fixture(&input, pack).expect("fixture");
        let a = fixture.players["A"];
        let b = fixture.players["B"];
        assert!(visible_hand(&fixture.engine, a, b).is_empty());
        let executed = execute_fixture(fixture, &input).expect("execute and replay");
        assert_eq!(
            executed.report.category,
            CaseCategory::Legal,
            "{:?}",
            executed.report
        );
        assert_eq!(visible_hand(&executed.fixture.engine, a, a).len(), 2);
        assert!(visible_hand(&executed.fixture.engine, b, a).is_empty());
        assert_eq!(
            visible_hand(&executed.fixture.engine, a, b).len(),
            usize::from(!empty_hand && !self_target)
        );
        let events = executed
            .fixture
            .engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .collect::<Vec<_>>();
        let inspection = events
            .iter()
            .position(|event| matches!(event.kind, MagicEventKind::ObjectKnowledgeGranted { .. }));
        if empty_hand {
            assert!(inspection.is_none());
        } else {
            let event = events[inspection.expect("hand inspection")];
            assert_eq!(event.visibility, VisibilityScope::Players(vec![a]));
            let MagicEventKind::ObjectKnowledgeGranted { grants, .. } = &event.kind else {
                unreachable!()
            };
            assert_eq!(grants.len(), 1);
        }
    }
}

pub(crate) fn inspection_draw_foundation_limits_knowledge_to_the_inspected_snapshot() {
    let compiler = CasePackCompiler::for_named_cards(&["Island"]).expect("compiler");
    let parsed = parse_input(FOUNDATION, "inspection-draw.mtg").expect("parse");
    let pack = compiler.compile_fixture(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let fixture = build_fixture(&input, pack).expect("fixture");
    let a = fixture.players["A"];
    let b = fixture.players["B"];
    let known = [fixture.objects["known_one"], fixture.objects["known_two"]];
    assert!(visible_hand(&fixture.engine, a, b).is_empty());
    let executed = execute_fixture(fixture, &input).expect("execute and replay");
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}",
        executed.report
    );
    let visible = visible_hand(&executed.fixture.engine, a, b);
    assert_eq!(visible.len(), 2);
    assert!(known.iter().all(|object| visible.contains(object)));
    assert_eq!(visible_hand(&executed.fixture.engine, b, b).len(), 3);
    assert_eq!(visible_hand(&executed.fixture.engine, a, a).len(), 1);
    assert!(visible_hand(&executed.fixture.engine, b, a).is_empty());
    let events = executed
        .fixture
        .engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .collect::<Vec<_>>();
    let inspection = events
        .iter()
        .position(|event| matches!(event.kind, MagicEventKind::ObjectKnowledgeGranted { .. }))
        .expect("inspection");
    assert_eq!(
        events[inspection].visibility,
        VisibilityScope::Players(vec![a])
    );
    // Hand inspection is applied before the caster draws.
    let draw = events
        .iter()
        .position(|event| {
            matches!(&event.kind,
        MagicEventKind::CardsDrawn { player, .. } if *player == a)
        })
        .expect("draw");
    assert!(inspection < draw);
}

pub(crate) fn private_observations_disclose_only_the_bound_cards_to_the_viewer() {
    use vizier_magic::state::CardObservation;

    let compiler = CasePackCompiler::for_named_cards(&[
        "Forest",
        "Merfolk Observer",
        "Mishra's Bauble",
        "Rootwater Mystic",
        "Savannah Lions",
        "Wanderguard Sentry",
    ])
    .expect("private observation cards");
    for (source, inspected) in [
        (
            include_str!(
                "../../../compliance/cases/foundation/library-movement/private-inspection-activated.mtg"
            ),
            &["inspected"][..],
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/library-movement/private-inspection-entry-library.mtg"
            ),
            &["inspected"][..],
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/library-movement/private-inspection-entry-hand.mtg"
            ),
            &["forest", "lions"][..],
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/library-movement/private-inspection-delayed-draw.mtg"
            ),
            &["inspected"][..],
        ),
    ] {
        let parsed = parse_input(source, "private-observation.mtg").expect("parse");
        let pack = compiler.compile_fixture(&parsed).expect("compile");
        let input = elaborate_input(parsed, &pack).expect("elaborate");
        let fixture = build_fixture(&input, pack).expect("fixture");
        let controller = fixture.players["A"];
        let mut expected: Vec<_> = inspected
            .iter()
            .map(|name| fixture.objects[*name])
            .collect();
        let executed = execute_fixture(fixture, &input).expect("execute and replay");
        assert_eq!(
            executed.report.category,
            CaseCategory::Legal,
            "{:?}",
            executed.report
        );
        let mut observed = Vec::new();
        for event in executed
            .fixture
            .engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
        {
            if let MagicEventKind::ObjectKnowledgeGranted {
                viewer,
                grants,
                observation: Some(CardObservation::Looked),
                ..
            } = &event.kind
            {
                assert_eq!(*viewer, controller);
                assert_eq!(event.visibility, VisibilityScope::Players(vec![controller]));
                observed.extend(grants.iter().map(|grant| grant.object));
            }
        }
        expected.sort_unstable();
        observed.sort_unstable();
        assert_eq!(observed, expected);
    }
}

#[test]
fn face_down_inspection_only_discloses_a_live_legal_target() {
    use vizier_magic::{VisiblePermanentDefinition, state::CardObservation};

    let compiler = CasePackCompiler::for_named_cards(&[
        "Aven Soulgazer",
        "Glacial Stalker",
        "Smoke Teller",
        "Woolly Loxodon",
    ])
    .expect("printed inspection and morph cards");
    let legal_target = include_str!(
        "../../../compliance/cases/foundation/02-casting/inspect-face-down-creature.mtg"
    );
    let expired_target = include_str!(
        "../../../compliance/cases/foundation/02-casting/inspect-face-up-before-resolution.mtg"
    );
    for source in [legal_target, expired_target] {
        let parsed = parse_input(source, "face-down-inspection.mtg").expect("parse");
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
        let engine = &executed.fixture.engine;
        let viewer = executed.fixture.players["A"];
        let looked: Vec<_> = engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .filter_map(|event| match &event.kind {
                MagicEventKind::ObjectKnowledgeGranted {
                    viewer: recipient,
                    grants,
                    observation: Some(CardObservation::Looked),
                    ..
                } => {
                    assert_eq!(*recipient, viewer);
                    assert_eq!(event.visibility, VisibilityScope::Players(vec![viewer]));
                    Some(grants.as_slice())
                }
                _ => None,
            })
            .flatten()
            .map(|grant| grant.object)
            .collect();

        if source == expired_target {
            assert!(looked.is_empty());
            continue;
        }

        let aliases = crate::observe::live_aliases(engine, &executed.lineages);
        assert_eq!(looked, [aliases["inspected"]]);
        let face = engine
            .card_pack()
            .id_for_oracle("49d06291-c8cb-4e22-b178-d0598582b2ee")
            .expect("Glacial Stalker");
        for (seat, expected) in [
            ("A", VisiblePermanentDefinition::Card(face)),
            ("B", VisiblePermanentDefinition::Card(face)),
            ("C", VisiblePermanentDefinition::FaceDown),
        ] {
            let mut projection = ViewerProjection::new(executed.fixture.players[seat], 1);
            let view = engine.project_with(&mut projection);
            let inspected = view
                .battlefield
                .iter()
                .find(|permanent| {
                    projection.resolve(permanent.handle) == Some(aliases["inspected"])
                })
                .expect("inspected permanent");
            assert_eq!(inspected.definition, expected);
            if seat != "B" {
                let other = view
                    .battlefield
                    .iter()
                    .find(|permanent| {
                        projection.resolve(permanent.handle) == Some(aliases["other"])
                    })
                    .expect("untargeted permanent");
                assert_eq!(other.definition, VisiblePermanentDefinition::FaceDown);
            }
        }
    }
}
