use std::collections::BTreeSet;

use crate::ability_spec::activated_effects;
use crate::{AbilityAst, EffectRecipient, EffectSpec};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(crate) fn source_activation_parts(
    activation: crate::ActivationSpec,
    costs: impl IntoIterator<Item = crate::AdditionalCostSpec>,
) -> AbilityAst {
    let mut ast = activated_effects(
        activation,
        Vec::new(),
        vec![EffectSpec::Transform {
            recipient: EffectRecipient::Source,
        }],
        None,
    );
    if let AbilityAst::ActivatedEffects {
        additional_costs, ..
    } = &mut ast
    {
        additional_costs.extend(costs);
    }
    ast
}

pub(crate) fn lower_source() -> Program {
    let target = Register::new(0, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::TransformObject,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::TransformObject,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
        ruleset_for_cards,
    };

    fn source(front: &str, back: &str, keywords: &[&str]) -> String {
        serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f137",
            "name": "Generic Front // Generic Back",
            "layout": "transform",
            "keywords": keywords,
            "card_faces": [
                {
                    "name": "Generic Front", "mana_cost": "{1}",
                    "type_line": "Creature — Human", "oracle_text": front,
                    "power": "1", "toughness": "2"
                },
                {
                    "name": "Generic Back", "type_line": "Creature — Vampire",
                    "oracle_text": back, "power": "3", "toughness": "3"
                }
            ]
        })
        .to_string()
    }

    pub(crate) fn assertions() {
        crate::compiler_flip_tests::flip_halves_compile_render_and_round_trip_with_shared_mana_and_color();
        crate::compiler_triggers::upkeep_transform::tests::both_faces_compile_render_and_catalog_round_trip();
        crate::compiler_day_night_tests::assertions();
        transform_activated_forms_compile_and_render();
        transform_near_miss_is_not_lowered();
    }

    #[test]
    fn printed_vildin_pack_alpha_binds_the_entered_permanent() {
        let source = include_str!("testdata/geier-reach-bandit-source.json");
        let rules = default_ruleset().expect("ruleset");
        // JSONL Loader expects a single line, unlike the readable pinned fixture.
        let json: serde_json::Value = serde_json::from_str(source).expect("pinned printing");
        let source = json.to_string();
        let compiled = crate::compile_oracle_fixture(&source, &rules).expect("both printed faces");
        let expected = vizier_content_magic::convert_program::optional_entered_object();
        let lowered = compiled
            .abilities
            .iter()
            .find(|ability| ability.program == expected)
            .expect("typed optional transform");
        let trigger = lowered.spec.trigger.as_ref().expect("trigger");
        assert_eq!(trigger.subject, crate::TriggerSubject::Any);
        assert_eq!(
            trigger.controller_scope,
            crate::TriggerControllerScope::SourceController
        );
        assert_eq!(
            trigger.object_filter,
            Some(crate::TargetSpecPredicate::PermanentSubtype(
                "Werewolf".to_owned()
            )),
        );
        let linked = ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).expect("linked");
        linked
            .verify(&expected)
            .expect("ordered choice and action are verified");
        let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
        let card = &catalog.cards[0];
        let [front, back] = card.faces.as_slice() else {
            panic!("expected both printed faces");
        };
        let renderer = RulesTextRenderer::new(&catalog, ReminderPolicy::None);
        let [front, back_text] = [*front, *back].map(|face| {
            let report = renderer.render_face(card.id, face);
            assert!(report.is_complete(), "{:?}", report.errors);
            report.plain_text(&catalog).expect("rendered text")
        });
        assert!(
            back_text.contains("Whenever a Werewolf you control enters, you may transform it.")
        );
        assert_eq!(
            front
                .lines()
                .chain(back_text.lines())
                .filter(|line| line.contains("transform"))
                .count(),
            3
        );
        let mut mutant = catalog.clone();
        let ability = mutant
            .abilities
            .iter_mut()
            .find(|ability| {
                ability.trigger.as_ref().is_some_and(|trigger| {
                    trigger.captures == [vizier_content_magic::TriggerCapture::ZoneChangeSuccessor]
                })
            })
            .expect("entered-object trigger");
        ability.trigger.as_mut().unwrap().activation_kind_filter =
            vizier_content_magic::TriggerActivationKindFilter::NonMana;
        let report = RulesTextRenderer::new(&mutant, ReminderPolicy::None)
            .render_face(mutant.cards[0].id, *back);
        assert!(
            !report.is_complete(),
            "unrepresented trigger filters must not be hidden"
        );
    }

    fn transform_activated_forms_compile_and_render() {
        let rules = default_ruleset().expect("ruleset");
        for (front, back, keywords) in [
            (
                "{6}: Transform this creature.",
                "Flying",
                vec!["Transform", "Flying"],
            ),
            (
                "{T}, Tap an untapped Vampire you control: Transform this creature.",
                "",
                vec!["Transform"],
            ),
            (
                "{4}{R/P}: Transform this creature. Activate only as a sorcery. ({R/P} can be paid with either {R} or 2 life.)",
                "Menace (This creature can't be blocked except by two or more creatures.)",
                vec!["Transform", "Menace"],
            ),
        ] {
            let compiled = compile_json_line(&source(front, back, &keywords), &rules)
                .unwrap_or_else(|error| panic!("{front}: {:?}", error.diagnostics));
            assert_eq!(compiled.card.faces.len(), 2);
            assert!(
                compiled.abilities[0]
                    .program
                    .operations
                    .iter()
                    .any(|operation| matches!(
                        operation,
                        vizier_rules::Operation::ApplyAction {
                            kind: vizier_rules::ActionKind::TransformObject,
                            ..
                        }
                    )),
                "{front}: {:?}",
                compiled.abilities[0].program.operations
            );
            let linked =
                ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).expect("card ruleset");
            let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
            let card = &catalog.cards[0];
            assert!(
                catalog
                    .face(card.faces[0])
                    .expect("front face")
                    .keywords
                    .is_empty()
            );
            assert_eq!(
                catalog
                    .face(card.faces[1])
                    .expect("back face")
                    .keywords
                    .len(),
                usize::from(!back.is_empty()),
            );
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{front}: {:?}", report.errors);
            assert!(
                report
                    .plain_text(&catalog)
                    .expect("rules text")
                    .contains("Transform this creature.")
            );
        }
    }

    fn transform_near_miss_is_not_lowered() {
        let rules = default_ruleset().expect("ruleset");
        let text = source(
            "{6}: Transfigure this creature.",
            "Flying",
            &["Transform", "Flying"],
        );
        assert!(compile_json_line(&text, &rules).is_err());
    }
}
