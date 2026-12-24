use super::*;

#[test]
fn acquisition_requires_both_events_and_the_current_turn() {
    let mut json = serde_json::json!({"kind":"Compare","args":{
        "left":{"kind":"EventHistory","args":{"window":"ThisTurn","measure":"Occurrences",
            "event":{"AnyOf":[
                {"ControlChanges":{"from":{"kind":"All"},"to":{"kind":"One","args":{"kind":"AbilityController"}},"objects":{"kind":"SameObject","args":{"kind":"Source"}}}},
                {"Player":{"event":"EntersUnderControl","players":{"kind":"All"},"objects":{"kind":"AllOf","args":[
                    {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}},
                    {"kind":"SameObject","args":{"kind":"Source"}}
                ]}}}
            ]}}}, "test":{"kind":"Compare","args":{"comparison":"Greater","value":{"kind":"Constant","args":0}}}
    }});
    let condition: ir::Condition = serde_json::from_value(json.clone()).unwrap();
    assert!(source_acquired_history(&condition));
    json["args"]["left"]["args"]["event"]["AnyOf"]
        .as_array_mut()
        .unwrap()
        .pop();
    let missing: ir::Condition = serde_json::from_value(json).unwrap();
    assert!(!source_acquired_history(&missing));
}
