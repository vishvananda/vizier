use oracle_ir_grammar::model::ir;
use serde_json::json;
use vizier_content_magic::GiftKind;
use vizier_rules::{Operation, ProposalKind, QueryKind};

use super::{Lowering, gift_card};

#[test]
fn gift_modes_and_face_local_mana_keep_the_prefix_and_mode_programs() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (back, variable, modal) in [
        (false, false, true),
        (false, true, false),
        (true, false, false),
        (true, true, true),
    ] {
        let text = if modal {
            "Gift a card\nChoose one —\n• You gain 2 life.\n• You gain 3 life."
        } else {
            "Gift a card\nYou gain 2 life."
        };
        let face = json!({"name":"Generic Gift Face", "type_line":"Instant",
            "mana_cost":if variable { "{X}" } else { "{0}" }, "oracle_text":text});
        let source = if back {
            json!({"oracle_id":"00000000-0000-4000-8000-000000009175",
                "name":"Generic Plain Face // Generic Gift Face", "layout":"modal_dfc",
                "card_faces":[{"name":"Generic Plain Face", "type_line":"Instant",
                    "mana_cost":"{0}", "oracle_text":"You gain 1 life."}, face]})
        } else {
            let mut source = face;
            source["oracle_id"] = json!("00000000-0000-4000-8000-000000009175");
            source["layout"] = json!("normal");
            source
        };
        let source: crate::CardSource = serde_json::from_value(source).unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, super::super::super::CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let face_index = usize::from(back);
        assert_eq!(card.card.faces[face_index].gift, Some(GiftKind::Card));
        let ability = card
            .abilities
            .iter()
            .find(|ability| {
                ability.face_index as usize == face_index
                    && matches!(
                        ability.program.operations.first(),
                        Some(Operation::Query {
                            kind: QueryKind::GiftWasPromised,
                            ..
                        })
                    )
            })
            .expect("gift spell on the selected face");
        assert_eq!(ability.modes.len(), if modal { 2 } else { 0 });
        if modal {
            assert!(matches!(ability.program.operations.as_slice(), [
                Operation::Query { kind: QueryKind::GiftWasPromised, .. },
                Operation::If { then_operations, else_operations, .. },
                Operation::If { .. }, Operation::Return,
            ] if else_operations.is_empty() && then_operations.iter().any(|op| matches!(op,
                Operation::ProposeEvent { kind: ProposalKind::Draw, .. }))));
            assert_ne!(ability.modes[0].program, ability.modes[1].program);
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        crate::build_catalog(vec![card], &linked).unwrap();
    }
}

#[test]
fn modal_gift_refuses_a_promise_dependent_mode_body() {
    let mut spell: serde_json::Value = serde_json::from_str(include_str!(
        "../testdata/collective-brutality-v240-ability.json"
    ))
    .unwrap();
    let modes = &mut spell["args"]["announcement"]["modes"];
    modes["count"]["maximum"] = json!({"kind":"Constant", "args":1});
    modes["rules"]["surcharge"] = serde_json::Value::Null;
    for (index, mode) in modes["options"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        mode["announcement"]["targets"] = json!([]);
        mode["body"] = json!({"instructions":[{"kind":"Effect", "args":{
            "result":u32::MAX, "operation":{"kind":"Draw", "args":{
                "players":{"kind":"One", "args":{"kind":"AbilityController"}},
                "amount":{"kind":"Constant", "args":index + 1}
            }}
        }}]});
    }
    let unpaid: ir::Ability = serde_json::from_value(spell.clone()).unwrap();
    spell["args"]["announcement"]["modes"]["options"][0]["body"]["instructions"][0]["args"]["operation"]
        ["args"]["amount"]["args"] = json!(4);
    let paid: ir::Ability = serde_json::from_value(spell).unwrap();
    let delivery: ir::Program = serde_json::from_value(json!({"instructions":[{
        "kind":"Effect", "args":{"result":u32::MAX, "operation":{"kind":"Draw", "args":{
            "players":{"kind":"One", "args":{"kind":"GiftedPlayer"}},
            "amount":{"kind":"Constant", "args":1}
        }}}
    }]}))
    .unwrap();
    assert!(
        gift_card(
            &mut Lowering::default(),
            &unpaid,
            std::slice::from_ref(&delivery),
            &unpaid,
            &unpaid
        )
        .is_ok()
    );
    assert!(
        gift_card(
            &mut Lowering::default(),
            &unpaid,
            &[delivery],
            &paid,
            &unpaid
        )
        .is_err()
    );
}
