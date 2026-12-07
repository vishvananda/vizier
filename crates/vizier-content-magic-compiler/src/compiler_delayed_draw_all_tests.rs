use crate::{ReminderPolicy, RulesTextRenderer, build_catalog, default_ruleset, ruleset_for_cards};
use vizier_rules::{ActionKind, Operation};

pub(crate) fn assigned_all_cards_compile_and_render() {
    let mut failures = Vec::new();
    for (name, kind, oracle) in [
        (
            "Carrier Pigeons",
            "Creature — Bird",
            "Flying\nWhen this creature enters, draw a card at the beginning of the next turn's upkeep.",
        ),
        (
            "Burnout",
            "Instant",
            "Counter target instant spell if it's blue.\nDraw a card at the beginning of the next turn's upkeep.",
        ),
        (
            "Fevered Strength",
            "Instant",
            "Target creature gets +2/+0 until end of turn.\nDraw a card at the beginning of the next turn's upkeep.",
        ),
        (
            "Foresight",
            "Sorcery",
            "Search your library for three cards, exile them, then shuffle.\nDraw a card at the beginning of the next turn's upkeep.",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000008001",
            "name": name,
            "layout": "normal",
            "mana_cost": "{1}{U}",
            "type_line": kind,
            "oracle_text": oracle,
            "power": if name == "Carrier Pigeons" { Some("1") } else { None },
            "toughness": if name == "Carrier Pigeons" { Some("1") } else { None },
            "keywords": if name == "Carrier Pigeons" { vec!["Flying"] } else { vec![] },
        });
        let base = default_ruleset().expect("ruleset");
        let card = match crate::compile_oracle_fixture(&source.to_string(), &base) {
            Ok(card) => card,
            Err(error) => {
                failures.push(format!("{name}: {error:?}"));
                continue;
            }
        };
        if name == "Burnout" {
            let operations = &card.abilities[0].program.operations;
            let conditional = operations.iter().position(|operation| {
                matches!(operation, Operation::If { then_operations, else_operations, .. }
                    if else_operations.is_empty()
                        && matches!(then_operations.as_slice(),
                            [Operation::ApplyAction { kind: ActionKind::CounterStackObject, .. }]))
            });
            let schedule = operations.iter().position(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::ScheduleProgram,
                        ..
                    }
                )
            });
            assert!(
                matches!((conditional, schedule), (Some(a), Some(b)) if a < b),
                "Burnout must schedule its draw even when the target is not blue: {operations:?}"
            );
        }
        if name == "Foresight" {
            let operations = &card.abilities[0].program.operations;
            assert!(
                operations.iter().any(|operation| matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::ScheduleProgram,
                        ..
                    }
                )),
                "Foresight must schedule its draw after searching: {operations:?}"
            );
        }
        let ruleset =
            ruleset_for_cards(&base, std::slice::from_ref(&card)).expect("linked ruleset");
        let catalog = build_catalog(vec![card], &ruleset).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        if !report.is_complete() || report.plain_text(&catalog).as_deref() != Ok(oracle) {
            failures.push(format!(
                "{name}: render errors {:?}, text {:?}",
                report.errors,
                report.plain_text(&catalog)
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
