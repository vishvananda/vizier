use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_oracle_fixture, default_ruleset,
    ruleset_for_cards,
};
use vizier_rules::{ActionKind, Operation, QueryKind};

pub(crate) fn chosen_color_mana_compiles_costs_and_renders_from_typed_ir() {
    let ruleset = default_ruleset().unwrap();
    for (kind, subject, stats) in [
        ("Artifact", "artifact", false),
        ("Creature — Druid", "creature", true),
        ("Land", "land", false),
    ] {
        for cost in ["{T}", "{1}, {T}", "{U}", "Sacrifice this artifact"] {
            let cost = cost.replace("this artifact", &format!("this {subject}"));
            let oracle = format!(
                "As this {subject} enters, choose a color.\n{cost}: Add one mana of the chosen color."
            );
            let mut source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000001901",
                "name": "Generic Choice Source", "layout": "normal", "type_line": kind,
                "oracle_text": oracle,
            });
            if stats {
                source["power"] = "1".into();
                source["toughness"] = "3".into();
            }
            let card = compile_oracle_fixture(&source.to_string(), &ruleset)
                .unwrap_or_else(|error| panic!("{oracle}: {error:?}"));
            let mana = card.abilities.last().unwrap();
            assert!(mana.spec.activation.as_ref().unwrap().mana_ability);
            let operations = &mana.program.operations;
            let color = operations
                .iter()
                .find_map(|operation| match operation {
                    Operation::Query {
                        out,
                        kind: QueryKind::ObjectChosenColor,
                        ..
                    } => Some(*out),
                    _ => None,
                })
                .expect("chosen color query");
            assert!(
                operations.iter().any(|operation| matches!(
                    operation,
                    Operation::If { then_operations, else_operations, .. }
                        if else_operations.is_empty() && then_operations.iter().any(|op| matches!(op,
                            Operation::ApplyAction { kind: ActionKind::AddResource, inputs, .. }
                                if inputs.get(1) == Some(&color)))
                )),
                "{oracle}"
            );
            let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
            let catalog = build_catalog(vec![card], &linked).unwrap();
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .unwrap();
            assert_eq!(rendered, oracle);
        }
    }
}
