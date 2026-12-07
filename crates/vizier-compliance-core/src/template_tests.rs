use super::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn vectors() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../compliance/spec/vectors/templates")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// An instance as the vectors' JSON spells it: an integer binding is carried as its digits.
fn instance(value: &serde_json::Value) -> Instance {
    let field = |name: &str| value[name].as_str().expect(name).to_owned();
    Instance {
        case_id: field("case_id"),
        card: field("card"),
        tags: value["tags"]
            .as_array()
            .expect("tags")
            .iter()
            .map(|tag| tag.as_str().expect("tag").to_owned())
            .collect(),
        bindings: value["bindings"]
            .as_object()
            .expect("bindings")
            .iter()
            .map(|(name, bound)| {
                let spelling = match bound {
                    serde_json::Value::String(text) => text.clone(),
                    other => other.to_string(),
                };
                (name.clone(), spelling)
            })
            .collect(),
    }
}

fn instance_file(path: &Path) -> Instance {
    instance(&serde_json::from_str(&read(path)).expect("instance.json"))
}

#[test]
fn every_valid_vector_expands_to_its_recorded_cases() {
    for name in ["subject-only", "parameters", "typed", "catalog-subject"] {
        let directory = vectors().join(name);
        let input = read(&directory.join("input.mtg"));
        let check = read(&directory.join("input.check"));
        let instance = instance_file(&directory.join("instance.json"));
        assert_eq!(
            expand_input(&input, None).unwrap(),
            read(&directory.join("standalone.mtg")),
            "{name}"
        );
        assert_eq!(
            expand_check(&check, &input, None).unwrap(),
            read(&directory.join("standalone.check")),
            "{name}"
        );
        assert_eq!(
            expand_input(&input, Some(&instance)).unwrap(),
            read(&directory.join("instance.mtg")),
            "{name}"
        );
        assert_eq!(
            expand_check(&check, &input, Some(&instance)).unwrap(),
            read(&directory.join("instance.check")),
            "{name}"
        );
    }
}

#[test]
fn every_invalid_vector_is_refused() {
    let invalid = vectors().join("invalid");
    let mut refused = 0;
    for entry in std::fs::read_dir(&invalid).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|extension| extension == "mtg") {
            assert!(
                expand_input(&read(&path), None).is_err(),
                "{}",
                path.display()
            );
            refused += 1;
        }
    }
    assert_eq!(refused, 14);
    let instances: serde_json::Value =
        serde_json::from_str(&read(&invalid.join("instances.json"))).unwrap();
    let entries = instances.as_object().unwrap();
    assert_eq!(entries.len(), 4);
    for (name, entry) in entries {
        let input = read(&invalid.join(entry["input"].as_str().unwrap()));
        let bad = instance(&entry["instance"]);
        assert!(expand_input(&input, Some(&bad)).is_err(), "{name}");
    }
}

fn integers(pairs: &[(&str, i64)]) -> Values {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), Some(Value::Integer(*value))))
        .collect()
}

#[test]
fn placeholders_are_integer_sums_and_differences_over_declared_names() {
    let values = integers(&[("bonus", 3)]);
    assert_eq!(evaluate("bonus - -1 + 1", &values), Ok(5));
    assert_eq!(evaluate("2+bonus", &values), Ok(5));
    for bad in [
        "bonus * 2",
        "bonus +",
        "+ bonus",
        "-bonus",
        "2 bonus",
        "",
        "missing",
    ] {
        assert!(evaluate(bad, &values).is_err(), "{bad}");
    }
    assert!(!is_template("compliance = 3;\n"));
    assert!(is_template("compliance = 4;\n"));
}

#[test]
fn typed_values_parse_and_render_their_canonical_spelling() {
    for (spelling, canonical, kind) in [
        ("7", "7", "integer"),
        ("-2", "-2", "integer"),
        ("white", "white", "word"),
        ("\"caf\u{e9}\"", "\"caf\\u00e9\"", "string"),
        ("[white,blue]", "[white, blue]", "list"),
        ("[ \"Legendary\" , bear ]", "[\"Legendary\", bear]", "list"),
        ("[]", "[]", "list"),
        (
            "{white:1,colorless: 2}",
            "{ white: 1, colorless: 2 }",
            "map",
        ),
        ("{ }", "{}", "map"),
    ] {
        let value = parse_value(spelling).unwrap_or_else(|error| panic!("{spelling}: {error}"));
        assert_eq!(value.render(), canonical, "{spelling}");
        assert_eq!(value.kind(), kind, "{spelling}");
        assert_eq!(parse_value(&value.render()), Ok(value), "{spelling}");
    }
    assert_eq!(
        parse_value("[\"caf\\u00e9\"]").unwrap().render(),
        "[\"caf\\u00e9\"]"
    );
    for bad in [
        "none",
        "[white,]",
        "[white blue]",
        "{ white: a }",
        "{ white: 1, white: 2 }",
        "{ white }",
        "\"unterminated",
        "\"\\ud800\"",
        "a-b",
        "[\"open]",
        "",
    ] {
        assert!(parse_value(bad).is_err(), "{bad}");
    }
    assert_eq!(parse_binding("none"), Ok(None));
    assert_eq!(parse_binding("3"), Ok(Some(Value::Integer(3))));
}

#[test]
fn an_absent_optional_placeholder_omits_its_whole_line() {
    let mut values = integers(&[("power", 2)]);
    values.insert(
        "supertypes".to_owned(),
        Some(parse_value("[\"Legendary\"]").unwrap()),
    );
    values.insert(
        "pool".to_owned(),
        Some(parse_value("{ green: 1 }").unwrap()),
    );
    let text = "a;\n$c.power = %{power?};\n$c.supertypes = %{supertypes?};\n  mana A = %{pool};\nz = %{power + 1};\n";
    assert_eq!(
        substitute(text, &values).unwrap(),
        "a;\n$c.power = 2;\n$c.supertypes = [\"Legendary\"];\n  mana A = { green: 1 };\nz = 3;\n"
    );
    values.insert("power".to_owned(), None);
    values.insert("supertypes".to_owned(), None);
    let text = "a;\n$c.power = %{power?};\n$c.supertypes = %{supertypes?}; # %{not a placeholder}\n  mana A = %{pool};\nlast = %{power?}";
    assert_eq!(
        substitute(text, &values).unwrap(),
        "a;\n  mana A = { green: 1 };\n"
    );
    for bad in [
        "%{power}",
        "%{power + 1}",
        "%{pool + 1}",
        "%{2 + power?}",
        "%{pool?}x%{power}",
        "%{missing?}",
    ] {
        assert!(substitute(bad, &values).is_err(), "{bad}");
    }
    let empty: BTreeMap<String, Option<Value>> = BTreeMap::new();
    assert_eq!(substitute("plain", &empty).unwrap(), "plain");
}
