use super::{
    ScryfallAdapterError, ScryfallSetImportError, decode_scryfall_json_line,
    import_scryfall_set_json_lines, import_scryfall_sets_json_lines,
};

const BEAR_ID: &str = "00000000-0000-4000-8000-000000000001";
const LAND_ID: &str = "00000000-0000-4000-8000-000000000002";

#[test]
fn raw_adapter_classifies_nonsemantic_scryfall_fields() {
    let source = raw_card(
        BEAR_ID,
        "Any Bear",
        "Creature — Bear",
        r#","artist":"Example","prices":{"usd":"1.00"},"legalities":{"legacy":"legal"},"game_changer":true,"game_changer_category":"combo","attraction_lights":[2,6],"variation_of":"10000000-0000-4000-8000-000000000002","flavor_name":"Printed Alias""#,
    );
    let decoded = decode_scryfall_json_line(&source).expect("raw Scryfall source");
    assert_eq!(decoded.oracle_id, BEAR_ID);
    assert!(decoded.audit_sidecar.is_empty());
}

#[test]
fn etched_marketplace_id_does_not_change_compiled_semantics() {
    // Scryfall identifies this as the separate etched printing's product ID:
    // https://scryfall.com/docs/api/cards
    let oracle = r#","mana_cost":"{R}","oracle_text":"Any Bolt deals 3 damage to any target.""#;
    let baseline = decode_scryfall_json_line(&raw_card(BEAR_ID, "Any Bolt", "Instant", oracle))
        .expect("baseline source");
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::CardCompilerInput::Oracle(baseline.clone())
        .compile(&ruleset)
        .expect("compiled baseline");
    assert_eq!(compiled.coverage.status, crate::CoverageStatus::Parsed);
    assert_eq!(compiled.abilities.len(), 1);
    for product_id in ["240823", "240824", "null"] {
        let extra = format!(r#"{oracle},"tcgplayer_etched_id":{product_id}"#);
        let decoded = decode_scryfall_json_line(&raw_card(BEAR_ID, "Any Bolt", "Instant", &extra))
            .expect("source with marketplace metadata");
        assert_eq!(decoded, baseline);
        assert_eq!(
            crate::CardCompilerInput::Oracle(decoded)
                .compile(&ruleset)
                .expect("compiled source"),
            compiled
        );
    }
}

#[test]
fn raw_adapter_rejects_an_unclassified_field() {
    let source = raw_card(
        BEAR_ID,
        "Any Bear",
        "Creature — Bear",
        r#", "tcgplayer_etched_id": 240823, "future_rule": true"#,
    );
    let error = decode_scryfall_json_line(&source).expect_err("unknown source field");
    assert!(
        matches!(error, ScryfallAdapterError::UnknownFields(fields) if fields == ["future_rule"])
    );
}

#[test]
fn set_import_selects_once_and_applies_pinned_printing_facts() {
    let ignored = raw_card(
        "00000000-0000-4000-8000-000000000099",
        "Ignored",
        "Creature — Human",
        r#", "future_rule": true"#,
    );
    let land = raw_card(LAND_ID, "Dual", "Land — Swamp Mountain", "");
    let bear = raw_card(BEAR_ID, "Any Bear", "Creature — Bear", "");
    let bulk = format!("{ignored}\n{land}\n{bear}\n");
    let cards = import_scryfall_set_json_lines(&bulk, &inventory()).expect("selected set");
    assert_eq!(cards.len(), 2);
    assert_eq!(cards[0].oracle_id, BEAR_ID);
    assert_eq!(cards[1].oracle_id, LAND_ID);
    assert_eq!(cards[1].set.as_deref(), Some("2ED"));
    assert_eq!(cards[1].collector_number.as_deref(), Some("2"));
    assert_eq!(cards[1].games, ["paper"]);
    assert!(cards[1].original_set_codes.is_empty());
    assert_eq!(cards[1].id, None);
    assert_eq!(cards[1].scryfall_uri, None);
}

#[test]
fn set_import_only_fully_decodes_selected_records() {
    let ignored = r#"{"oracle_id":"00000000-0000-4000-8000-000000000099","name":7}"#;
    let land = raw_card(LAND_ID, "Dual", "Land — Swamp Mountain", "");
    let bear = raw_card(BEAR_ID, "Any Bear", "Creature — Bear", "");
    let bulk = format!("{ignored}\n{land}\n{bear}\n");

    let cards = import_scryfall_set_json_lines(&bulk, &inventory()).expect("selected set");

    assert_eq!(cards.len(), 2);
}

#[test]
fn set_import_preserves_canonical_collector_identifiers() {
    let bulk = raw_card(BEAR_ID, "Any Bear", "Creature — Bear", "");
    let inventory = format!(
        r#"{{
  "schema_version": 2,
  "set_code": "ARN",
  "oracle_release": "oracle-test",
  "oracle_sha256": "{hash}",
  "membership_sha256": "{hash}",
  "printing_count": 2,
  "oracle_card_count": 1,
  "cards": [
    {{"name":"Any Bear","oracle_id":"{BEAR_ID}","collector_numbers":["2†","80a"]}}
  ]
}}"#,
        hash = "0".repeat(64),
    );

    let cards = import_scryfall_set_json_lines(&bulk, &inventory).expect("selected set");

    assert_eq!(cards[0].set.as_deref(), Some("ARN"));
    assert_eq!(cards[0].collector_number.as_deref(), Some("2†"));
}

#[test]
fn set_import_accepts_prefixed_collectors_and_rejects_malformed_ones() {
    let bulk = raw_card(BEAR_ID, "Any Bear", "Creature — Bear", "");
    let inventory_with = |collector: &str| {
        let mut value: serde_json::Value =
            serde_json::from_str(&bear_inventory()).expect("inventory");
        value["schema_version"] = 2.into();
        value["cards"][0]["collector_numbers"] = serde_json::json!([collector]);
        value.to_string()
    };
    for collector in ["S7", "XLN-217", "VS"] {
        let cards = import_scryfall_set_json_lines(&bulk, &inventory_with(collector))
            .expect("prefixed collector");
        assert_eq!(cards[0].collector_number.as_deref(), Some(collector));
    }
    for collector in ["", " S7", "S7|1", "S\u{7}7"] {
        let error = import_scryfall_set_json_lines(&bulk, &inventory_with(collector))
            .expect_err("malformed collector");
        assert!(matches!(error, ScryfallSetImportError::InvalidInventory(_)));
    }
}

#[test]
fn set_import_requires_strings_in_inventory_schema_two() {
    let bulk = raw_card(BEAR_ID, "Any Bear", "Creature — Bear", "");
    let inventory = format!(
        r#"{{
  "schema_version": 2,
  "set_code": "ARN",
  "oracle_release": "oracle-test",
  "oracle_sha256": "{hash}",
  "membership_sha256": "{hash}",
  "printing_count": 1,
  "oracle_card_count": 1,
  "cards": [
    {{"name":"Any Bear","oracle_id":"{BEAR_ID}","collector_numbers":[2]}}
  ]
}}"#,
        hash = "0".repeat(64),
    );

    let error = import_scryfall_set_json_lines(&bulk, &inventory)
        .expect_err("schema two integer collector");

    assert!(matches!(error, ScryfallSetImportError::InventoryJson(_)));
}

#[test]
fn set_import_carries_schema_three_original_set_provenance() {
    let bulk = raw_card(BEAR_ID, "Mountain", "Basic Land — Mountain", "");
    let inventory = format!(
        r#"{{
  "schema_version": 3,
  "set_code": "ARN",
  "oracle_release": "oracle-test",
  "oracle_sha256": "{hash}",
  "membership_sha256": "{hash}",
  "printing_count": 1,
  "oracle_card_count": 1,
  "cards": [
    {{"name":"Mountain","oracle_id":"{BEAR_ID}","collector_numbers":[92],"original_set_codes":["LEA"]}}
  ]
}}"#,
        hash = "0".repeat(64),
    );

    let cards = import_scryfall_set_json_lines(&bulk, &inventory).expect("selected set");

    assert_eq!(cards[0].original_set_codes, ["LEA"]);
    assert_eq!(cards[0].collector_number.as_deref(), Some("92"));
}

#[test]
fn schema_three_rejects_noncanonical_original_set_provenance() {
    let bulk = raw_card(BEAR_ID, "Any Bear", "Creature — Bear", "");
    let inventory = format!(
        r#"{{
  "schema_version": 3,
  "set_code": "ARN",
  "oracle_release": "oracle-test",
  "oracle_sha256": "{hash}",
  "membership_sha256": "{hash}",
  "printing_count": 1,
  "oracle_card_count": 1,
  "cards": [
    {{"name":"Any Bear","oracle_id":"{BEAR_ID}","collector_numbers":["1"],"original_set_codes":["arn"]}}
  ]
}}"#,
        hash = "0".repeat(64),
    );

    let error =
        import_scryfall_set_json_lines(&bulk, &inventory).expect_err("lowercase original set code");

    assert!(matches!(error, ScryfallSetImportError::InvalidInventory(_)));
}

#[test]
fn set_import_reports_missing_oracle_id_by_variant() {
    let bulk = raw_card(BEAR_ID, "Any Bear", "Creature — Bear", "");
    let error = import_scryfall_set_json_lines(&bulk, &inventory()).expect_err("missing land");
    assert!(matches!(error, ScryfallSetImportError::MissingOracleIds(_)));
}

#[test]
fn batch_import_preserves_each_sets_order_and_printing_provenance() {
    let ignored = r#"{"oracle_id":"ignored","name":7,"future_rule":true}"#;
    let land = raw_card(LAND_ID, "Dual", "Land — Swamp Mountain", "");
    let bear = raw_card(BEAR_ID, "Any Bear", "Creature — Bear", "");
    let bulk = format!("\n{ignored}\n{land}\n{bear}\n{ignored}\n");
    let first = inventory();
    let mut second: serde_json::Value = serde_json::from_str(&first).expect("inventory");
    second["schema_version"] = 3.into();
    second["set_code"] = "ARN".into();
    second["printing_count"] = 2.into();
    second["cards"].as_array_mut().expect("cards").reverse();
    for (card, collector) in second["cards"]
        .as_array_mut()
        .expect("cards")
        .iter_mut()
        .zip(["80a", "2†"])
    {
        card["collector_numbers"] = serde_json::json!([collector]);
        card["original_set_codes"] = serde_json::json!(["LEA", "LEB"]);
    }
    let second = second.to_string();
    let sets = import_scryfall_sets_json_lines(&bulk, &[&first, &second]).expect("batch");
    assert_eq!(sets.len(), 2);
    for (cards, inventory) in sets.iter().zip([&first, &second]) {
        assert_eq!(
            *cards,
            import_scryfall_set_json_lines(&bulk, inventory).expect("single")
        );
    }
    assert_eq!(sets[0][0].oracle_id, BEAR_ID);
    assert_eq!(sets[0][0].set.as_deref(), Some("2ED"));
    assert_eq!(sets[0][0].collector_number.as_deref(), Some("1"));
    assert!(sets[0][0].original_set_codes.is_empty());
    assert_eq!(sets[1][0].oracle_id, LAND_ID);
    assert_eq!(sets[1][0].set.as_deref(), Some("ARN"));
    assert_eq!(sets[1][0].collector_number.as_deref(), Some("80a"));
    assert_eq!(sets[1][1].collector_number.as_deref(), Some("2†"));
    assert_eq!(sets[1][0].original_set_codes, ["LEA", "LEB"]);
}

#[test]
fn batch_import_rejects_missing_or_mismatched_cards_in_later_sets() {
    let bear = raw_card(BEAR_ID, "Any Bear", "Creature — Bear", "");
    let first = bear_inventory();
    let error = import_scryfall_sets_json_lines(&bear, &[&first, &inventory()])
        .expect_err("later set needs land");
    assert!(matches!(error, ScryfallSetImportError::MissingOracleIds(ids) if ids == [LAND_ID]));
    let second = first.replace("Any Bear", "Wrong Bear");
    let error = import_scryfall_sets_json_lines(&bear, &[&first, &second])
        .expect_err("shared identity has conflicting name");
    assert!(
        matches!(error, ScryfallSetImportError::NameMismatch { expected, actual }
        if expected == "Wrong Bear" && actual == "Any Bear")
    );
}

#[test]
fn batch_import_checks_the_entire_stream_and_later_selected_fields() {
    let bear = raw_card(BEAR_ID, "Any Bear", "Creature — Bear", "");
    let land = raw_card(LAND_ID, "Dual", "Land — Swamp Mountain", "");
    let first = bear_inventory();
    let second = inventory();
    let inventories = [&first[..], &second[..]];
    let duplicate = format!("{bear}\n{land}\n{land}\n");
    let error = import_scryfall_sets_json_lines(&duplicate, &inventories)
        .expect_err("late repeated selected identity");
    assert!(matches!(error, ScryfallSetImportError::DuplicateOracleId(id) if id == LAND_ID));
    let malformed = format!("{bear}\n{land}\n\n{{\"oracle_id\": 7}}\n");
    let error = import_scryfall_sets_json_lines(&malformed, &inventories)
        .expect_err("malformed unrelated identity");
    assert!(matches!(
        error,
        ScryfallSetImportError::Source { line: 4, .. }
    ));
    let unknown = raw_card(
        LAND_ID,
        "Dual",
        "Land — Swamp Mountain",
        r#", "future_rule": true"#,
    );
    let bulk = format!("{bear}\n{unknown}\n");
    assert!(import_scryfall_set_json_lines(&bulk, &first).is_ok());
    let error = import_scryfall_sets_json_lines(&bulk, &inventories)
        .expect_err("later set selected an unclassified source field");
    assert!(matches!(
        error,
        ScryfallSetImportError::Source {
            line: 2,
            source: ScryfallAdapterError::UnknownFields(_)
        }
    ));
}

#[test]
fn batch_import_validates_all_inventories_and_requires_a_set() {
    let bear = raw_card(BEAR_ID, "Any Bear", "Creature — Bear", "");
    let first = bear_inventory();
    let invalid = first.replace("2ED", "bad");
    let error = import_scryfall_sets_json_lines(&bear, &[&first, &invalid])
        .expect_err("invalid later inventory");
    assert!(matches!(error, ScryfallSetImportError::InvalidInventory(_)));
    let error = import_scryfall_sets_json_lines(&bear, &[]).expect_err("no sets");
    assert!(matches!(error, ScryfallSetImportError::InvalidInventory(_)));
}

fn bear_inventory() -> String {
    let mut value: serde_json::Value = serde_json::from_str(&inventory()).expect("inventory");
    value["printing_count"] = 1.into();
    value["oracle_card_count"] = 1.into();
    value["cards"].as_array_mut().expect("cards").truncate(1);
    value.to_string()
}

fn raw_card(oracle_id: &str, name: &str, type_line: &str, extra: &str) -> String {
    format!(
        r#"{{"object":"card","lang":"en","id":"10000000-0000-4000-8000-000000000001","oracle_id":"{oracle_id}","name":"{name}","layout":"normal","type_line":"{type_line}","set":"tst","collector_number":"1","games":["paper"],"scryfall_uri":"https://example.invalid"{extra}}}"#
    )
}

fn inventory() -> String {
    format!(
        r#"{{
  "schema_version": 1,
  "set_code": "2ED",
  "oracle_release": "oracle-test",
  "oracle_sha256": "{hash}",
  "membership_sha256": "{hash}",
  "printing_count": 3,
  "oracle_card_count": 2,
  "cards": [
    {{"name":"Any Bear","oracle_id":"{BEAR_ID}","collector_numbers":[1]}},
    {{"name":"Dual","oracle_id":"{LAND_ID}","collector_numbers":[2,3]}}
  ]
}}"#,
        hash = "0".repeat(64),
    )
}
