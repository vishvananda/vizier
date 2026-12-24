use super::*;

#[test]
fn planeswalker_history_requires_candidate_and_source_incarnations() {
    let mut value = serde_json::json!({"kind":"Zone","args":{
    "scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[
        {"kind":"CardType","args":"Planeswalker"},
        {"kind":"Condition","args":{"kind":"Compare","args":{
            "left":{"kind":"EventHistory","args":{"event":{"Damage":{
                "sources":{"kind":"SameObject","args":{"kind":"Source"}},"source_kind":"Permanent",
                "recipients":{"Objects":{"kind":"SameObject","args":{"kind":"Candidate"}}},
                "kind":"Any","grouping":"SourceRecipient","subject":"Recipient"}},
                "measure":"Occurrences","window":"ThisGame"}},
            "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}}}}
    ]}}});
    let parse = |value| serde_json::from_value::<ir::ObjectSet>(value).unwrap();
    assert!(planeswalkers_damaged_by_source(&parse(value.clone())));
    let damage =
        &mut value["args"]["filter"]["args"][1]["args"]["args"]["left"]["args"]["event"]["Damage"];
    damage["recipients"]["Objects"]["args"]["kind"] = "Source".into();
    assert!(!planeswalkers_damaged_by_source(&parse(value.clone())));
    let damage =
        &mut value["args"]["filter"]["args"][1]["args"]["args"]["left"]["args"]["event"]["Damage"];
    damage["recipients"]["Objects"]["args"]["kind"] = "Candidate".into();
    damage["sources"]["args"]["kind"] = "Candidate".into();
    assert!(!planeswalkers_damaged_by_source(&parse(value)));
}
