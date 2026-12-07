//! CR 702.86: each instance is an independent, mandatory attack trigger.
use crate::{AbilityAst, SourceTapCondition, TriggerControllerScope, TriggerPlayer, TriggerStep};

pub(crate) fn ability(amount: u16) -> AbilityAst {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::EndOfCombat,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.event = crate::TriggerEventKind::AttackersDeclared;
    trigger.step = None;
    trigger.subject = crate::TriggerSubject::Source;
    trigger.resolution_sacrifice = Some(crate::ResolutionSacrificeSpec {
        unless_opponent_counters: None,
        predicate: crate::TargetSpecPredicate::Permanent,
        controller: TriggerPlayer::DefendingPlayer,
        chooser: crate::ResolutionSacrificeChooser::Controller,
        exclude_source: false,
        source_only: false,
        minimum: amount,
        effect_on: crate::ResolutionSacrificeOutcome::Always,
    });
    crate::ability_spec::trigger_ast(trigger, Vec::new())
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::*;

    pub(crate) fn numeric_instances_compile_render_and_round_trip() {
        let ruleset = default_ruleset().unwrap();
        for (text, amounts) in [
            ("Annihilator 0", vec![0]),
            ("Annihilator 1", vec![1]),
            ("Annihilator 6", vec![6]),
            (
                "Annihilator 2 (Whenever this creature attacks, defending player sacrifices two permanents of their choice.)",
                vec![2],
            ),
            ("Trample, haste, annihilator 1", vec![1]),
            ("Annihilator 2, annihilator 3", vec![2, 3]),
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000a086", "name": "Generic Attack Host",
                "layout": "normal", "type_line": "Creature", "oracle_text": text,
                "power": "3", "toughness": "4", "keywords": ["Annihilator", "Trample", "Haste"]
            })
            .to_string();
            let mut without_metadata: serde_json::Value = serde_json::from_str(&source).unwrap();
            without_metadata.as_object_mut().unwrap().remove("keywords");
            compile_json_line(&without_metadata.to_string(), &ruleset)
                .expect("keyword metadata is optional");
            let compiled = compile_json_line(&source, &ruleset).unwrap();
            let evidence = draft_evidence(&[compiled]).unwrap();
            let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = load_cardpack(&bytes).unwrap();
            assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
            let catalog = &loaded.catalog;
            let decoded = catalog
                .abilities
                .iter()
                .filter_map(|ability| vizier_content_magic::annihilator_amount(catalog, ability))
                .collect::<Vec<_>>();
            assert_eq!(decoded, amounts);
            let rendered = RulesTextRenderer::new(catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            for ability in &catalog.abilities {
                if vizier_content_magic::annihilator_amount(catalog, ability).is_some() {
                    let mut corrupt = ability.clone();
                    corrupt.resolution_sacrifice.as_mut().unwrap().controller =
                        TriggerPlayer::AbilityController;
                    assert!(vizier_content_magic::annihilator_amount(catalog, &corrupt).is_none());
                    corrupt = ability.clone();
                    corrupt.trigger.as_mut().unwrap().captures.clear();
                    assert!(vizier_content_magic::annihilator_amount(catalog, &corrupt).is_none());
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod exemplar_tests {
    pub(crate) fn exact_oracle_exemplars_compile() {
        let ruleset = crate::default_ruleset().unwrap();
        let mut failures = Vec::new();
        for source in include_str!("../tests/fixtures/annihilator-exemplars.jsonl").lines() {
            match crate::compile_json_line(source, &ruleset) {
                Err(error) => failures.push(format!("{error:#?}")),
                Ok(compiled) => {
                    let evidence = crate::draft_evidence(&[compiled]).unwrap();
                    let artifact = crate::compile_cardpack_artifact(source, &evidence)
                        .expect("exemplar artifact");
                    let loaded = crate::load_cardpack(&artifact).unwrap();
                    let catalog = &loaded.catalog;
                    let report =
                        crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
                            .render_card(catalog.cards[0].id);
                    if report.is_complete() {
                        let printed: serde_json::Value = serde_json::from_str(source).unwrap();
                        let keywords: Vec<String> =
                            serde_json::from_value(printed["keywords"].clone()).unwrap();
                        let actual = report.plain_text(catalog).unwrap();
                        assert_eq!(
                            crate::normalize_oracle_for_comparison(&actual, &keywords).unwrap(),
                            crate::normalize_oracle_for_comparison(
                                printed["oracle_text"].as_str().unwrap(),
                                &keywords
                            )
                            .unwrap(),
                            "{source}"
                        );
                    } else {
                        failures.push(format!("{source}: {:?}", report.errors));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }
}
