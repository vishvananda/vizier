//! Parses suspend's printed count and mana cost into typed face data.

use crate::source::SuspendSpec;
use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

use crate::{AbilityAst, AbilityZone, CardCoverage, EffectSpec};

/// Suspend grants haste on resolution without a printed haste ability.
pub(super) fn collect_keywords(
    spec: Option<&SuspendSpec>,
    keywords: &mut std::collections::BTreeSet<String>,
) {
    if spec.is_some() {
        keywords.insert("Haste".to_owned());
    }
}

pub(super) fn ability(_spec: &SuspendSpec) -> AbilityAst {
    let trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::SourceController,
        crate::SourceTapCondition::Any,
    );
    AbilityAst::TriggeredEffects {
        trigger: Box::new(trigger),
        active_zones: vec![AbilityZone::Exile],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::ChangeSourceCounters {
            counter: crate::CounterKind::Time,
            amount: crate::ResolutionNumberExpression::Constant(-1),
            maximum: None,
        }],
        duration: None,
    }
}

pub(super) fn record(coverage: &mut CardCoverage) {
    coverage
        .syntax_forms
        .insert("keyword.suspend_mana".to_owned());
    coverage.mechanic_ids.insert("casting.suspend".to_owned());
}

pub(super) fn parse_registered_registry()
-> &'static vizier_content_text::syntax::SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.keyword.suspend.mana",
            mechanic: "casting.suspend",
            recognizer: (),
            fixtures: &["fixtures/cards/registered-keyword-procedures.jsonl"],
        }])
        .expect("Suspend registration has fixtures")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    use vizier_content_text::syntax_evidence::descriptors;
    descriptors(parse_registered_registry())
}

#[cfg(test)]
pub(crate) mod tests {
    #[test]
    fn suspend_compiles_and_roundtrips_typed_counts_and_costs() {
        crate::compiler_plot::tests::plot_oracle_roundtrips_cost_trigger_and_library_effect();
        self::suspend_counts_and_mana_costs_are_typed();
        self::similar_words_and_malformed_suspend_do_not_parse();
        self::printed_suspend_roundtrips_as_typed_count_and_cost();
        self::suspend_rendering_preserves_printed_position_among_effects_and_keywords();
    }

    use crate::{
        ReminderPolicy, RulesTextRenderer, default_ruleset, draft_evidence, load_cardpack,
    };

    fn suspend_rendering_preserves_printed_position_among_effects_and_keywords() {
        let ruleset = default_ruleset().expect("ruleset");
        for (type_line, text) in [
            ("Sorcery", "Suspend 2—{0}\nYou gain 20 life."),
            ("Sorcery", "You gain 20 life.\nSuspend 2—{0}"),
            ("Creature", "Suspend 2—{0}\nFlying\n{T}: Add {C}."),
            ("Creature", "Flying\nSuspend 2—{0}\n{T}: Add {C}."),
            ("Creature", "Flying\n{T}: Add {C}.\nSuspend 2—{0}"),
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000007266",
                "name": "Generic Ordered Suspend Subject",
                "layout": "normal", "mana_cost": "{3}{G}",
                "type_line": type_line, "oracle_text": text,
                "power": "3", "toughness": "3",
                "keywords": if type_line == "Creature" { vec!["Suspend", "Flying"] } else { vec!["Suspend"] }
            }).to_string();
            let compiled =
                crate::compile_oracle_fixture(&source, &ruleset).expect("compile ordered text");
            let evidence = draft_evidence(&[compiled]).expect("evidence");
            let artifact =
                crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
            let loaded = load_cardpack(&artifact).expect("load artifact");
            let card = &loaded.catalog.cards[0];
            let face = loaded.catalog.face(card.default_face).expect("face");
            let renderer = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None);
            let printed = renderer.render_card(card.id);
            assert!(printed.is_complete(), "{text}: {:?}", printed.errors);
            assert_eq!(printed.plain_text(&loaded.catalog).expect("printed"), text);
            let current = renderer.render_current(face.name, &face.abilities, &face.keywords, &[]);
            assert!(current.is_complete(), "{text}: {:?}", current.errors);
            assert_eq!(current.plain_text(&loaded.catalog).expect("current"), text);
        }
    }

    fn suspend_source(text: &str) -> String {
        serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000007262",
            "name": "Generic Time Beast", "layout": "normal", "type_line": "Creature — Beast",
            "mana_cost": "{4}{G}{G}", "oracle_text": text, "power": "5", "toughness": "5",
            "keywords": ["Suspend"],
        })
        .to_string()
    }

    pub(crate) fn suspend_counts_and_mana_costs_are_typed() {
        let rules = default_ruleset().unwrap();
        for (text, count, symbols) in [
            ("Suspend 5—{G}", 5, vec!["G"]),
            ("Suspend 4—{1}{U}", 4, vec!["1", "U"]),
            ("Suspend 12—{2}{B}{B}", 12, vec!["2", "B", "B"]),
        ] {
            let card = crate::compile_oracle_fixture(&suspend_source(text), &rules).expect(text);
            let parsed = card.card.faces[0].suspend.as_ref().unwrap();
            assert_eq!(parsed.time_counters, count);
            assert_eq!(
                parsed.mana_cost,
                crate::catalog_builder::parse_mana_cost(
                    &symbols
                        .iter()
                        .map(|text| (*text).to_owned())
                        .collect::<Vec<_>>(),
                )
                .unwrap(),
            );
        }
    }

    pub(crate) fn similar_words_and_malformed_suspend_do_not_parse() {
        let rules = default_ruleset().unwrap();
        for text in [
            "Suspended 5—{G}",
            "Suspend five—{G}",
            "Suspend 5—G",
            "Suspend 5—{G}, draw a card",
        ] {
            assert!(
                crate::compile_oracle_fixture(&suspend_source(text), &rules).is_err(),
                "{text}"
            );
        }
    }

    pub(crate) fn printed_suspend_roundtrips_as_typed_count_and_cost() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007262","name":"Generic Time Beast","layout":"normal","mana_cost":"{4}{G}{G}","type_line":"Creature — Beast","oracle_text":"Suspend 5—{G} (Rather than cast this card from your hand, you may pay {G} and exile it with five time counters on it. At the beginning of your upkeep, remove a time counter. When the last is removed, you may cast it without paying its mana cost. It has haste.)","power":"5","toughness":"5","keywords":["Suspend"]}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("suspend compiles");
        let spec = compiled.card.faces[0]
            .suspend
            .as_ref()
            .expect("typed suspend");
        assert_eq!(spec.time_counters, 5);
        assert_eq!(
            spec.mana_cost.symbols,
            [crate::ManaSymbol::Kind(crate::ManaKind::Green)]
        );
        assert!(compiled.card.keywords.is_empty());
        let evidence = draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = load_cardpack(&artifact).expect("load artifact");
        assert!(
            loaded.catalog.registries.keywords.id_for("Haste").is_some(),
            "suspend's granted haste must not depend on unrelated printed keywords"
        );
        let face = loaded
            .catalog
            .face(loaded.catalog.cards[0].default_face)
            .expect("face");
        assert_eq!(face.suspend.expect("suspend").time_counters, 5);
        let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .expect("render rules text");
        assert_eq!(rendered, "Suspend 5—{G}");
    }
}
