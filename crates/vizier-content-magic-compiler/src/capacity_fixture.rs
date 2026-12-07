//! Deterministic capacity-cardpack fixture construction.
//!
//! This is public only so release profiling tools and the capacity gate share
//! exactly one 10,000-definition input generator.

use std::collections::BTreeMap;

use serde_json::{Value, json};

const SOURCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/unlimited-candidates.jsonl"
));
const TEMPLATE_NAMES: [&str; 20] = [
    "Grizzly Bears",
    "Lightning Bolt",
    "Giant Growth",
    "Counterspell",
    "Soul Net",
    "The Hive",
    "Animate Dead",
    "Sengir Vampire",
    "Birds of Paradise",
    "Healing Salve",
    "Fireball",
    "Clone",
    "Plague Rats",
    "Berserk",
    "Balance",
    "Kudzu",
    "Black Lotus",
    "Serra Angel",
    "Demonic Tutor",
    "Disintegrate",
];

/// Builds deterministic JSONL for a capacity cardpack.
///
/// # Panics
///
/// Panics only when the checked-in Unlimited candidate fixture is malformed or
/// no longer contains the capacity templates. Repository verification owns
/// both inputs.
#[must_use]
pub fn generated_source(count: usize, reverse_templates: bool) -> String {
    let templates = SOURCE
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("candidate JSON"))
        .filter_map(|value| {
            let name = value.get("name")?.as_str()?.to_owned();
            TEMPLATE_NAMES
                .contains(&name.as_str())
                .then_some((name, value))
        })
        .collect::<BTreeMap<_, _>>();
    assert_eq!(templates.len(), TEMPLATE_NAMES.len());
    let mut lines = (0..count)
        .map(|index| {
            let template_name = TEMPLATE_NAMES[index % TEMPLATE_NAMES.len()];
            let mut value = templates[template_name].clone();
            let generated_name = format!("Capacity {index:05} {template_name}");
            value["oracle_id"] = json!(format!("f0000000-0000-4000-8000-{index:012x}"));
            value["name"] = json!(generated_name);
            value["set"] = json!("CAP");
            value["collector_number"] = json!((index + 1).to_string());
            replace_name(&mut value["oracle_text"], template_name, &generated_name);
            if let Some(parts) = value.get_mut("all_parts").and_then(Value::as_array_mut) {
                for part in parts {
                    if part.get("name").and_then(Value::as_str) == Some(template_name) {
                        part["name"] = json!(generated_name);
                    }
                }
            }
            serde_json::to_string(&value).expect("generated capacity JSON")
        })
        .collect::<Vec<_>>();
    if reverse_templates {
        lines.reverse();
    }
    lines.sort_unstable();
    lines.join("\n") + "\n"
}

fn replace_name(value: &mut Value, original: &str, replacement: &str) {
    if let Some(text) = value.as_str() {
        *value = json!(text.replace(original, replacement));
    }
}
