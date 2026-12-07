use crate::{
    CaseCategory, build_fixture, compile_case_pack, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_magic::state::MagicEventKind;

const RING: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/sets/FEM/ring-of-renewal.mtg"
));
const LENG: &str =
    "  card \"Library of Leng\" as $leng { owner = A; controller = A; zone = battlefield; }\n";

#[test]
fn random_discard_precedes_draws_with_empty_hands_and_restored_placement_choices() {
    let pack = compile_case_pack(&[]).expect("canonical cards");
    for (empty_hand, placement) in [
        (false, None),
        (true, None),
        (false, Some(false)),
        (false, Some(true)),
    ] {
        let mut source = RING.to_owned();
        if empty_hand {
            source = source
                .lines()
                .filter(|line| !line.contains("zone = hand;"))
                .collect::<Vec<_>>()
                .join("\n");
        }
        let mut actions = "A activate $ring ability printed 1;\n  checkpoint;".to_owned();
        if let Some(topdeck) = placement {
            source = source.replace("state {\n", &format!("state {{\n{LENG}"));
            actions.push_str(if topdeck {
                "\n  A choose for $leng choice 0 = ordered [1];\n  checkpoint;"
            } else {
                "\n  A choose for $leng choice 0 = ordered [];\n  checkpoint;"
            });
        }
        source = source.replace("A activate $ring ability printed 1;", &actions);
        let parsed = parse_input(&source, "random-discard-draw.mtg").expect("parse");
        let input = elaborate_input(parsed, &pack).expect("elaborate");
        let fixture = build_fixture(&input, pack.clone()).expect("fixture");
        let executed = execute_fixture(fixture, &input).expect("execute ordered card flow");
        assert_eq!(executed.report.category, CaseCategory::Legal);
        assert!(executed.report.replay_checked);
        let output = serialize_observation(&observe(&executed, &input).expect("observe"))
            .expect("serialize observation");
        assert!(output.contains("A.cards_drawn = 2;"), "{output}");
        assert!(output.contains("$second_draw.zone = A.hand;"), "{output}");
        assert!(output.contains("stack.objects = [];"), "{output}");
        let events = executed
            .fixture
            .engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .map(|event| &event.kind)
            .collect::<Vec<_>>();
        let selection = events
            .iter()
            .position(|event| matches!(event, MagicEventKind::RegionRandomSelection(_)));
        let draw = events
            .iter()
            .position(|event| matches!(event, MagicEventKind::CardsDrawn { .. }))
            .expect("draw event");
        if empty_hand {
            assert!(selection.is_none(), "an empty hand consumes no random draw");
        } else {
            assert!(selection.expect("random selection") < draw);
            assert!(output.contains("$first_hand.zone = A.hand;"), "{output}");
            let expected = if placement == Some(true) {
                "$second_hand.zone = A.hand;"
            } else {
                "$second_hand.zone = A.graveyard;"
            };
            assert!(output.contains(expected), "{output}");
        }
        let expected = if placement == Some(true) {
            "$first_draw.zone = A.library;"
        } else {
            "$first_draw.zone = A.hand;"
        };
        assert!(output.contains(expected), "{output}");
    }
}
