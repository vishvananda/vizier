use super::*;
use crate::{ReminderPolicy, RulesTextRenderer, build_catalog, default_ruleset, ruleset_for_cards};

const CLAUSE: &str =
    "Tap target creature. It doesn't untap during its controller's next untap step.";

pub(crate) fn compiles_and_renders_tap_restriction_with_riders_and_activation() {
    let ruleset = default_ruleset().expect("ruleset");
    for text in [
        CLAUSE.to_owned(),
        format!("{CLAUSE}\nDraw a card."),
        format!("{CLAUSE}\nInvestigate."),
        format!("{CLAUSE}\nRebound"),
        format!("{{T}}: {CLAUSE}"),
        CLAUSE.replace("target creature", "target artifact"),
        CLAUSE.replace("target creature", "target creature an opponent controls"),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000009731",
            "name": "Generic Freezing Instruction", "layout": "normal", "mana_cost": "{U}",
            "type_line": if text.starts_with("{T}") { "Artifact" } else { "Instant" },
            "oracle_text": text,
        })
        .to_string();
        let card =
            crate::compile_oracle_fixture(&source, &ruleset).expect("compile composed instruction");
        if text == CLAUSE {
            let mut spec = card.abilities[0].spec.clone();
            spec.duration = Some(crate::EffectDuration::UntilEndOfTurn);
            assert!(lower(&spec).is_none());
        }
        let program = &card.abilities[0].program;
        let actions = program
            .operations
            .iter()
            .filter_map(|op| match op {
                Operation::ApplyAction { kind, .. } => Some(*kind),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(
            actions.starts_with(&[ActionKind::SetObjectTapped, ActionKind::RestrictObjectUntap]),
            "{text}: {actions:?}"
        );
        let card_ruleset =
            ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("ruleset");
        let catalog = build_catalog(vec![card], &card_ruleset).expect("catalog");
        let id = catalog
            .id_for_oracle("00000000-0000-4000-8000-000000009731")
            .expect("id");
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        let expected = if text.ends_with("Investigate.") {
            format!(
                "{text} (Create a Clue token. It's an artifact with \"{{2}}, Sacrifice this token: Draw a card.\")"
            )
        } else {
            text
        };
        assert_eq!(report.plain_text(&catalog).expect("render"), expected);
    }
}
