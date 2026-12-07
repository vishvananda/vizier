use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_cardpack_artifact, compile_json_line,
    default_ruleset, draft_evidence, encode_cardpack, load_cardpack, ruleset_for_cards,
};
use vizier_rules::{ActionKind, Operation};

fn source(text: &str) -> String {
    serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a138",
        "name":"Generic Megamorph Subject", "layout":"normal", "mana_cost":"{7}",
        "type_line":"Creature — Beast", "oracle_text":text, "power":"4", "toughness":"5",
        "keywords": if text.contains("Reach") { vec!["Reach", "Megamorph"] } else { vec!["Megamorph"] }}).to_string()
}

pub(crate) fn costs_lower_to_counter_bearing_special_action_and_render() {
    let base = default_ruleset().expect("ruleset");
    for cost in [
        "{0}",
        "{U}",
        "{5}",
        "{2}{B}",
        "{6}{G}",
        "{4}{R/G}{R/G}",
        "{X}{3}{W}",
    ] {
        let text = format!(
            "Megamorph {cost} (You may cast this card face down as a 2/2 creature for {{3}}. Turn it face up any time for its megamorph cost and put a +1/+1 counter on it.)"
        );
        let card = compile_json_line(&source(&text), &base).expect("megamorph");
        let action = &card.abilities[0];
        assert_eq!(action.mechanic_id, "megamorph");
        assert_eq!(action.syntax_form, "keyword.megamorph");
        assert_eq!(
            action.spec.effects,
            [crate::EffectSpec::TurnSourceFaceUpWithPlusOneCounter]
        );
        let symbols = crate::source::parse_mana_cost(cost).unwrap();
        let expected = crate::catalog_builder::parse_mana_cost(&symbols).unwrap();
        assert_eq!(
            action
                .spec
                .activation
                .as_ref()
                .and_then(|activation| activation.mana_cost.as_ref()),
            Some(&expected)
        );
        let mut morph = action.ast.clone();
        let crate::AbilityAst::ActivatedEffects { effects, .. } = &mut morph else {
            panic!("face-up special action");
        };
        effects.clear();
        assert_ne!(
            crate::hash::ability_ast_hash(&action.ast),
            crate::hash::ability_ast_hash(&morph)
        );
        assert!(action.program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::TurnSourceFaceUpWithPlusOneCounter,
                ..
            }
        )));
        let linked = ruleset_for_cards(&base, std::slice::from_ref(&card)).expect("linked");
        let catalog = build_catalog(vec![card], &linked).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("text"),
            format!("Megamorph {cost}")
        );
    }
}

pub(crate) fn near_miss_wording_and_nonmana_costs_refuse() {
    let base = default_ruleset().expect("ruleset");
    for text in [
        "Megamorph",
        "Megamorphy {U}",
        "Megamorph {Q}",
        "Megamorph {T}",
        "Megamorph {U}: Draw a card.",
    ] {
        assert!(compile_json_line(&source(text), &base).is_err(), "{text}");
    }
}

pub(crate) fn counter_bearing_action_round_trips_in_cardpack() {
    let text = source("Reach\nMegamorph {5}{G}");
    let base = default_ruleset().expect("ruleset");
    let card = compile_json_line(&text, &base).expect("compiled");
    let evidence = draft_evidence(&[card]).expect("evidence");
    let bytes = compile_cardpack_artifact(&text, &evidence).expect("artifact");
    let pack = load_cardpack(&bytes).expect("decoded");
    assert_eq!(encode_cardpack(&pack).expect("encoded"), bytes);
    assert!(
        pack.catalog
            .programs
            .iter()
            .any(|program| program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::TurnSourceFaceUpWithPlusOneCounter,
                    ..
                }
            )))
    );
}
