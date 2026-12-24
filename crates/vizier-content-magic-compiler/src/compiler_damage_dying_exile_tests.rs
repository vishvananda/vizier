use crate::{ReminderPolicy, RulesTextRenderer};
use vizier_rules::{ActionKind, Operation, ProposalKind};

pub(super) fn damage_death_rider_compiles_roundtrips_and_renders_generic_numbers() {
    let ruleset = crate::default_ruleset().unwrap();
    for amount in ["0", "1", "2", "4", "5", "X"] {
        let text = format!(
            "Generic Cinder deals {amount} damage to target creature. If that creature would die this turn, exile it instead."
        );
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000087601", "name": "Generic Cinder",
            "layout": "normal", "mana_cost": if amount == "X" { "{X}{R}" } else { "{R}" },
            "type_line": "Instant", "oracle_text": text,
        })
        .to_string();
        let compiled = crate::compiler::compile_oracle_fixture(&source, &ruleset).unwrap();
        let operations = &compiled.abilities[0].program.operations;
        let marker = operations
            .iter()
            .position(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::CreateDyingCreatureExileReplacement,
                        ..
                    }
                )
            })
            .unwrap();
        let damage = operations
            .iter()
            .position(|op| {
                matches!(
                    op,
                    Operation::ProposeEvent {
                        kind: ProposalKind::Damage,
                        ..
                    }
                )
            })
            .unwrap();
        assert!(damage < marker);
        assert!(
            !operations
                .iter()
                .any(|op| matches!(op, Operation::NativeCall { .. }))
        );
        assert!(compiled.abilities[0].continuous_programs.is_empty());
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&artifact).unwrap();
        let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&loaded.catalog).unwrap(), text);
    }
}
