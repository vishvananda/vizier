//! A recipient root visits on the same roll as the native engine.
use super::*;
use crate::state::{
    ATTRACTION_LIGHTS, DesignationOccurrenceId, DesignationState, Duration, RuleTag, RulesSource,
    Timestamp, TypedValue,
};
use vizier_core::ObjectId;

const BOOTH: &str = "2155f3d8-c876-42bc-b546-a476425a4133";

fn light(engine: &mut MagicEngine, object: ObjectId, bits: i64) {
    let component = engine
        .state
        .objects()
        .get(object)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .components()[0];
    std::sync::Arc::make_mut(&mut engine.state.components)
        .get_mut(component)
        .unwrap()
        .designations
        .push(DesignationState {
            id: DesignationOccurrenceId(u64::from(component.index()) + 1),
            kind: ATTRACTION_LIGHTS,
            slot: 0,
            value: TypedValue::Integer(vizier_core::CheckedI64::new(bits)),
            source: RulesSource::Rule(RuleTag(717)),
            created_at: Timestamp(0),
            duration: Duration::Permanent,
        });
}

#[test]
fn each_recipient_root_holds_the_lit_numbers_of_a_public_attraction() {
    let pack = CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","keywords":[],"produced_mana":["G"]}"#,
        "\n",
        r#"{"oracle_id":"2155f3d8-c876-42bc-b546-a476425a4133","name":"Information Booth","layout":"normal","mana_cost":"","type_line":"Artifact — Attraction","oracle_text":"Visit — Draw a card.","attraction_light_sets":[[2,6],[3,6]]}"#,
    ))
    .unwrap();
    // One card of the first player is on the battlefield.
    let (mut engine, _, _, shown, _) = crate::game::test_support::setup_battlefield_with_pack(
        MatchId([43; 16]),
        pack.clone(),
        &[BOOTH],
        &[],
    );
    let shown = shown[0];
    light(&mut engine, shown, (1 << 2) | (1 << 6));
    // A card in a hidden zone keeps its lit numbers to itself.
    let hidden = engine.objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))[0];
    light(&mut engine, hidden, (1 << 3) | (1 << 6));
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        assert_eq!(graph.attraction_lights.len(), 1);
        assert_eq!(graph.attraction_lights[0].lights, (1 << 2) | (1 << 6));
        let root = MagicEngine::from_semantic_graph(
            MatchId([44; 16]),
            [43; 32],
            pack.clone(),
            &graph,
            &truth(&engine, &graph),
        )
        .unwrap();
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
        // The same lit numbers and the same random state give the same
        // visits.
        let mut native = engine.clone();
        native.state.rng = root.state.rng;
        let visits = |engine: &MagicEngine| {
            engine
                .roll_to_visit_events(PlayerId(1))
                .unwrap()
                .iter()
                .filter(|event| {
                    matches!(
                        event,
                        crate::state::MagicEventKind::KeywordActionPerformed {
                            action: crate::state::PerformedKeywordAction::VisitAttraction,
                            ..
                        }
                    )
                })
                .count()
        };
        assert_eq!(visits(&native), visits(&root));
    }
}
