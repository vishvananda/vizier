use crate::{
    AbilityAst, EffectSpec, ManaColor, ReminderPolicy, RulesTextRenderer, StaticOperation,
    build_catalog, default_ruleset, ruleset_for_cards,
};

pub(crate) fn each_color_protection_compiles_to_one_typed_rule_and_renders() {
    let ruleset = default_ruleset().expect("ruleset");
    for (index, word, color) in [
        (1, "white", ManaColor::White),
        (2, "blue", ManaColor::Blue),
        (3, "black", ManaColor::Black),
        (4, "red", ManaColor::Red),
        (5, "green", ManaColor::Green),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-0000-0000-0000000008{index:02}","name":"Generic Protected Creature","layout":"normal","type_line":"Creature — Scout","oracle_text":"Protection from {word}","power":"2","toughness":"2","keywords":["Protection"]}}"#
        );
        let compiled =
            crate::compile_oracle_fixture(&source, &ruleset).expect("color protection compiles");
        assert_eq!(compiled.abilities.len(), 1, "{word}");
        assert!(matches!(
            &compiled.abilities[0].ast,
            AbilityAst::StaticEffects { effects, .. }
                if effects == &[EffectSpec::StaticProtectionFromColor(vizier_content_magic::PermanentSetColor::Constant(color))]
        ));
        assert_eq!(
            crate::decode_static_operation(&compiled.abilities[0].program),
            Ok(StaticOperation::ProtectionFromColor {
                color,
                source_attachment_exempt: false,
            })
        );
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{word}: {:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rendered"),
            format!("Protection from {word}")
        );
    }
}
