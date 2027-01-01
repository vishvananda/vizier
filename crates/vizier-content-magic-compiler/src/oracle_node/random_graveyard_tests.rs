//! Typed random choices after a public reorder, including the actor of each instruction.

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, DecisionKind, Operation, RegionKind, SelectorKind};

use crate::oracle_node::{NodeAbility, lower_in};

const READING: &str = r#"{"abilities":[{"args":{"announcement":{"modes":null,"targets":[]},"body":{"instructions":[{"args":{"operation":{"args":{"action":"ShuffleGraveyard","actor":{"args":{"kind":"AbilityController"},"kind":"One"}},"kind":"Keyword"},"result":4294967295},"kind":"Effect"},{"args":{"operation":{"args":{"constraints":["AtRandom"],"count":{"AsManyAsCan":{"args":1,"kind":"Constant"}},"objects":{"args":{"filter":{"kind":"Any"},"kind":"Card","scope":{"Players":{"players":{"args":{"kind":"AbilityController"},"kind":"One"},"zone":"Graveyard"}}},"kind":"Zone"},"player":{"args":{"args":{"kind":"AbilityController"},"kind":"OpponentsOf"},"kind":"OneOf"}},"kind":"ChooseObjects"},"result":0},"kind":"Effect"},{"args":{"condition":{"args":{"filter":{"args":"Creature","kind":"CardType"},"object":{"args":{"index":0,"phase":"After","result":0},"kind":"Result"}},"kind":"ObjectMatches"},"otherwise":{"instructions":[{"args":{"operation":{"args":{"destination":{"Exile":{"arrival":{"counters":[],"states":[]},"visibility":"FaceUp"}},"objects":{"args":{"args":{"index":0,"phase":"After","result":0},"kind":"Result"},"kind":"One"},"qualifiers":[]},"kind":"Move"},"result":4294967293},"kind":"Effect"}]},"then":{"instructions":[{"args":{"operation":{"args":{"destination":{"Battlefield":{"arrival":{"controller":null,"counters":[],"states":[],"tapped":false},"controller":{"Player":{"kind":"AbilityController"}}}},"objects":{"args":{"args":{"index":0,"phase":"After","result":0},"kind":"Result"},"kind":"One"},"qualifiers":[]},"kind":"Move"},"result":4294967294},"kind":"Effect"}]}},"kind":"If"}]}},"kind":"Spell"}],"characteristics":{"card_types":["Sorcery"],"color_indicator":[],"defense":null,"loyalty":null,"mana_cost":[{"Generic":2},{"Color":"Red"}],"power_toughness":null,"subtypes":[],"supertypes":[]},"name":"Search for Survivors","schema_version":248}"#;

#[test]
fn reorder_then_opponent_draw_uses_two_different_players() {
    let card: ir::Card = serde_json::from_str(READING).unwrap();
    let NodeAbility::Spell(body) = lower_in(0, &card.abilities[0], &card).unwrap() else {
        panic!("expected a spell")
    };
    assert!(body.targets.is_empty());
    assert!(vizier_rules::choice_prefix::staged_sequence(&body.program));
    let ops = &body.program.operations;
    let position = |test: fn(&Operation) -> bool| ops.iter().position(test).unwrap();
    let shuffle = position(|op| {
        matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::ShuffleGraveyard,
                ..
            }
        )
    });
    let ask = position(|op| {
        matches!(
            op,
            Operation::Choose {
                kind: DecisionKind::Player,
                ..
            }
        )
    });
    let read = position(|op| {
        matches!(
            op,
            Operation::ResolveRegion {
                kind: RegionKind::Graveyard,
                ..
            }
        )
    });
    let draw = position(|op| {
        matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::ObjectSelection,
                ..
            }
        )
    });
    assert!(shuffle < ask && ask < read && read < draw);
    let Operation::Choose {
        player,
        options,
        out,
        ..
    } = &ops[ask]
    else {
        unreachable!()
    };
    assert_ne!(player, out);
    assert!(ops[..ask].iter().any(|op| matches!(op,
        Operation::Select { out, selector: SelectorKind::OpponentChoiceOptions, .. }
            if out == options)));
    assert!(
        matches!(&ops[shuffle], Operation::ApplyAction { inputs, continuation_slot: None, .. }
        if inputs.as_slice() == [*player])
    );
    assert!(
        matches!(&ops[read], Operation::ResolveRegion { owner: Some(owner), .. }
        if owner == player)
    );
    let Operation::ApplyAction { inputs, .. } = &ops[draw] else {
        unreachable!()
    };
    let [chooser, _, _, required, random] = inputs.as_slice() else {
        panic!("expected a required random draw")
    };
    assert_eq!(chooser, out);
    assert_eq!(required, random);
    assert!(ops[..draw].iter().any(|op| matches!(op,
        Operation::ConstBool { out, value: true } if out == random)));
    assert!(ops[draw + 1..].iter().any(|op| matches!(op, Operation::If {
        then_operations, else_operations, ..
    } if !then_operations.is_empty() && !else_operations.is_empty())));
}

#[test]
fn chosen_reorder_and_optional_random_quantity_still_refuse() {
    let value: serde_json::Value = serde_json::from_str(READING).unwrap();
    let mut ordered = value.clone();
    let steps = &mut ordered["abilities"][0]["args"]["body"]["instructions"];
    steps[0]["args"]["operation"]["args"]["action"] = "ReorderGraveyard".into();
    let mut optional = value;
    let steps = &mut optional["abilities"][0]["args"]["body"]["instructions"];
    steps[1]["args"]["operation"]["args"]["count"] =
        serde_json::json!({"UpTo":{"kind":"Constant","args":1}});
    for rejected in [ordered, optional] {
        let card: ir::Card = serde_json::from_value(rejected).unwrap();
        assert!(lower_in(0, &card.abilities[0], &card).is_err());
    }
}
