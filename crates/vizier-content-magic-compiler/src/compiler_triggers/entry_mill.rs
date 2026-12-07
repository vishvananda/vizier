//! Source-entry milling uses the canonical controller-mill effect.
use crate::{AbilityAst, EffectRecipient, EffectSpec, PermanentType};

pub(crate) fn entry_mill(count: u16, recovery: bool) -> (AbilityAst, &'static str, &'static str) {
    let mut effects = vec![EffectSpec::Primitive(crate::EffectPrimitive::Mill {
        count: crate::NumberExpr::Constant(i64::from(count)),
        recipient: EffectRecipient::AbilityController,
    })];
    if recovery {
        effects.push(EffectSpec::Primitive(
            crate::EffectPrimitive::RegionCardSelection {
                source: vizier_rules::RegionKind::Graveyard,
                destination: vizier_rules::RegionKind::Library,
                filter: vec![PermanentType::Land],
            },
        ));
    }
    (
        super::source_entry_trigger_ast(None, None, effects),
        "trigger.source_enters_mill",
        if recovery {
            "trigger.source_enters_mill_then_may_move_region_card"
        } else {
            "trigger.source_enters_mill"
        },
    )
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(crate) fn entry_mill_recovery_lowers_in_order_and_rejects_mutated_operands() {
        let oracle = "When this creature enters, mill three cards. You may put a land card from your graveyard on top of your library.";
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000001", "name":"Generic Recovery", "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"2", "oracle_text":oracle});
        let base = crate::default_ruleset().unwrap();
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &base).expect("recovery");
        let program = &compiled.abilities[0].program;
        assert_eq!(
            vizier_content_magic::decode_entry_mill(program).unwrap(),
            (3, true)
        );
        let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled.clone()], &linked).unwrap();
        let text = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(text.is_complete(), "{:?}", text.errors);
        assert_eq!(text.plain_text(&catalog).unwrap(), oracle);
        for instruction in [0, 1, 5, 6] {
            let mut mutant = program.clone();
            let vizier_rules::Operation::ResolveRegion { kind, .. } =
                &mut mutant.operations[instruction]
            else {
                panic!("region");
            };
            *kind = vizier_rules::RegionKind::Hand;
            assert!(vizier_content_magic::decode_entry_mill(&mutant).is_err());
        }
        let mut mutant = program.clone();
        let vizier_rules::Operation::ConstInt { value, .. } = &mut mutant.operations[7] else {
            panic!("type mask");
        };
        *value = i64::from(PermanentType::Creature.runtime_bit());
        assert!(vizier_content_magic::decode_entry_mill(&mutant).is_err());
    }

    pub(crate) fn entry_mill_lowers_and_renders_without_card_identity() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (count, text) in [(1, "a card"), (3, "three cards"), (5, "five cards")] {
            let oracle = format!("When this creature enters, mill {text}.");
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000001",
                "name": "Generic Entry Miller", "layout": "normal",
                "type_line": "Creature", "power": "2", "toughness": "2",
                "oracle_text": oracle,
            });
            let compiled =
                crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("compile");
            assert!(matches!(compiled.abilities[0].spec.effects.as_slice(),
                [EffectSpec::Primitive(crate::EffectPrimitive::Mill { count: actual, recipient: EffectRecipient::AbilityController })] if *actual == crate::NumberExpr::Constant(i64::from(count))));
            let linked =
                crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("link");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).expect("text"), oracle);
        }
    }
}
