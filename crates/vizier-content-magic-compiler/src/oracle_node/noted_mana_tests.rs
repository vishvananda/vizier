use super::CompilePath;
use vizier_rules::{Operation, ProposalKind, QueryKind};

const TEXT: &str = "{1}, {T}: Put a charge counter on this artifact. Note the type of mana spent to pay this activation cost. Activate only if there are no charge counters on this artifact.\n{T}, Remove a charge counter from this artifact: Add one mana of this artifact's last noted type.";

fn source(text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"e2ad4b4d-d5fe-4a64-9b40-296c8fc8bcce",
        "name":"Jeweled Amulet", "layout":"normal", "mana_cost":"{0}",
        "type_line":"Artifact", "oracle_text":text,
    }))
    .unwrap()
}

#[test]
fn noted_payment_and_source_read_compile_to_catalog() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source(TEXT), &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let first = &card.abilities[0];
    assert_eq!(
        first.spec.activation.as_ref().unwrap().notes_mana_kind_slot,
        Some(0)
    );
    assert!(first.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            ..
        }
    )));
    let second = &card.abilities[1];
    assert!(second.spec.activation.as_ref().unwrap().mana_ability);
    let query = second
        .program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::Query {
                kind: QueryKind::ObjectStoredInteger,
                inputs,
                out,
            } = op
            {
                Some((inputs, out))
            } else {
                None
            }
        })
        .unwrap();
    let (query, kind) = query;
    assert_eq!(query[0], second.program.parameters[1]);
    assert!(second.program.operations.iter().any(|op| matches!(op,
        Operation::ConstInt { out, value: 0 } if *out == query[1])));
    assert!(second.program.operations.iter().any(|op| matches!(op,
        Operation::ConstInt { out, value: -1 } if *out == query[2])));
    let amount = second
        .program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::ApplyAction {
                kind: vizier_rules::ActionKind::AddResource,
                inputs,
                ..
            } = op
                && let [player, produced_kind, amount] = inputs.as_slice()
                && *player == second.program.parameters[0]
                && produced_kind == kind
            {
                return Some(*amount);
            }
            None
        })
        .expect("stored kind feeds mana production");
    assert!(second.program.operations.iter().any(|op| matches!(op,
        Operation::ConstInt { out, value: 1 } if *out == amount)));

    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert_eq!(
        catalog.abilities[0]
            .activation
            .as_ref()
            .unwrap()
            .notes_mana_kind_slot,
        Some(0)
    );
    assert!(
        catalog.abilities[1]
            .activation
            .as_ref()
            .unwrap()
            .is_mana_ability
    );
}

#[test]
fn note_refuses_an_amount_the_single_kind_receipt_cannot_store() {
    use oracle_ir_grammar::model::ir;
    let mut scope = super::bindings::Scope {
        resolution: super::bindings::Resolution::Activated,
        whole_step: true,
        final_step: true,
        bindings: super::bindings::Bindings::with_source(),
        ..Default::default()
    };
    let note = ir::Operation::Note(ir::NoteKind::ManaSpent { amount: true });
    assert!(
        super::operation::lower_operation(
            &mut super::context::Lowering::default(),
            &mut scope,
            &note
        )
        .is_err()
    );
}

#[test]
fn linked_exile_mana_production_compiles_to_the_runtime_rule() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"2b7e4e70-53b1-4d4f-bdcc-56c2e15f367a",
        "name":"Ice Cauldron", "layout":"normal", "mana_cost":"{4}",
        "type_line":"Artifact",
        "oracle_text":"{T}, Remove a charge counter from this artifact: Add this artifact's last noted type and amount of mana. Spend this mana only to cast the last card exiled with this artifact."
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.spec.activation.as_ref().unwrap().mana_ability);
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ConstCapturedRule {
            value: vizier_rules::CapturedRuleKind::RestoreLinkedExilePayment,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let program = catalog
        .program(catalog.abilities[0].programs.resolution.unwrap())
        .unwrap();
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ConstCapturedRule {
            value: vizier_rules::CapturedRuleKind::RestoreLinkedExilePayment,
            ..
        }
    )));
}

#[test]
fn linked_exile_mana_requires_the_exact_spending_restriction() {
    use oracle_ir_grammar::model::ir;
    let parse = |value| serde_json::from_value::<ir::Operation>(value).unwrap();
    let input = serde_json::json!({"kind":"AddMana","args":{
        "players":{"kind":"One","args":{"kind":"AbilityController"}},
        "mana":{"LastNoted":{"amount":true}},
        "restriction":{"CastSpell":{"kind":"SameObject","args":{
            "kind":"Earlier","args":{"what":"LastExiled","by":null}}}}
    }});
    let lower = |value| {
        let mut scope = super::bindings::Scope {
            resolution: super::bindings::Resolution::Activated,
            whole_step: true,
            final_step: true,
            bindings: super::bindings::Bindings::with_source(),
            ..Default::default()
        };
        super::operation::lower_operation(
            &mut super::context::Lowering::default(),
            &mut scope,
            &parse(value),
        )
        .is_ok()
    };
    assert!(lower(input.clone()));
    let mut changed = input;
    changed["args"]["restriction"] = serde_json::Value::Null;
    assert!(!lower(changed));
}
