//! Typed source-entry opponent discard.
use crate::{EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr};

pub(super) fn lower(effect: &EffectSpec) -> Option<vizier_rules::Program> {
    let EffectSpec::Primitive(EffectPrimitive::ChosenDiscard {
        count: NumberExpr::Constant(count),
        player: EffectRecipient::OpponentsOfAbilityController,
        chooser: EffectRecipient::OpponentsOfAbilityController,
    }) = effect
    else {
        return None;
    };
    (*count > 0).then(|| vizier_content_magic::opponent_discard_program(*count))
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::oracle_node::CompilePath;

    pub(crate) fn entry_discard_parses_lowers_and_renders_generic_sources() {
        let ruleset = crate::default_ruleset().unwrap();
        for (index, amount) in ["a card", "two cards"].into_iter().enumerate() {
            let text = format!("When this creature enters, each opponent discards {amount}.");
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000001",
                "name":"Generic Discard Host", "layout":"normal", "type_line":"Creature",
                "power":"2", "toughness":"2", "oracle_text":text});
            let source = serde_json::from_value(source).unwrap();
            let compiler = crate::OracleGrammarCompiler::shared().unwrap();
            let (path, result) = compiler.compile_with_path(&source, &ruleset);
            assert_eq!(path, CompilePath::Node);
            let card = result.unwrap();
            let matched = compiler.compile(&source, &ruleset).unwrap();
            assert_eq!(card.abilities[0].program, matched.abilities[0].program);
            assert_eq!(
                vizier_content_magic::decode_opponent_discard(&card.abilities[0].program),
                Some(i64::try_from(index).unwrap() + 1)
            );
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
        }
    }
    pub(crate) fn entry_discard_decoder_refuses_a_missing_capture() {
        let mut program = vizier_content_magic::opponent_discard_program(1);
        program.captures.clear();
        assert_eq!(
            vizier_content_magic::decode_opponent_discard(&program),
            None
        );
    }
}
