use crate::{ReminderPolicy, RulesTextRenderer, build_catalog, default_ruleset, ruleset_for_cards};
use vizier_rules::{ActionKind, Operation, ValueType};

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
        let ability = &card.abilities[0];
        if text == CLAUSE {
            assert_eq!(
                ability
                    .program
                    .parameters
                    .iter()
                    .map(|r| r.value_type)
                    .collect::<Vec<_>>(),
                [ValueType::Target, ValueType::Ability]
            );
        }
        {
            let program = &ability.program;
            let target = program.parameters[0];
            let mut instructions =
                program
                    .operations
                    .iter()
                    .filter_map(|operation| match operation {
                        Operation::ProposeEvent {
                            kind: vizier_rules::ProposalKind::TapState,
                            inputs,
                        }
                        | Operation::ApplyAction {
                            kind: ActionKind::SetObjectTapped,
                            inputs,
                            ..
                        } => Some((true, inputs)),
                        Operation::ApplyAction {
                            kind: ActionKind::RestrictObjectUntap,
                            inputs,
                            ..
                        } => Some((false, inputs)),
                        _ => None,
                    });
            let (Some((true, tap)), Some((false, restriction)), None) = (
                instructions.next(),
                instructions.next(),
                instructions.next(),
            ) else {
                panic!("tap followed by one restriction: {text}");
            };
            assert_eq!(tap[0], target);
            assert_eq!(restriction[0], target);
            assert!(program.operations.iter().any(|op| matches!(op,
                Operation::ConstBool { out, value: true } if *out == tap[1])));
            assert!(program.operations.iter().any(|op| matches!(op,
                Operation::ConstDuration { out, value: vizier_rules::CONTROLLER_UNTAP_PLACEHOLDER_DURATION } if *out == restriction[1])));
        }
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("ruleset");
        let catalog = build_catalog(vec![card], &linked).expect("catalog");
        let id = catalog
            .id_for_oracle("00000000-0000-4000-8000-000000009731")
            .expect("id");
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).expect("render"), text);
    }
}
