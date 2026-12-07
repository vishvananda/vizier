//! Adapt lowers to the existing conditional source-counter vocabulary.
use crate::{CounterKind, EffectCondition, EffectSpec, ResolutionNumberExpression};

pub(super) fn effect_for_amount(amount: i64) -> EffectSpec {
    EffectSpec::Conditional {
        condition: EffectCondition::SourceCounterCountExact {
            counter: CounterKind::PlusOnePlusOne,
            count: 0,
        },
        effect: Box::new(EffectSpec::ChangeSourceCounters {
            counter: CounterKind::PlusOnePlusOne,
            amount: ResolutionNumberExpression::Constant(amount),
            maximum: None,
        }),
        otherwise: None,
    }
}

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    if spec.kind != crate::AbilityKind::Activated || !spec.targets.is_empty() {
        return None;
    }
    let (effects, converts) = match spec.effects.as_slice() {
        [
            EffectSpec::Transform {
                recipient: crate::EffectRecipient::Source,
            },
            tail @ ..,
        ] => (tail, true),
        effects => (effects, false),
    };
    let [
        EffectSpec::Conditional {
            condition:
                EffectCondition::SourceCounterCountExact {
                    counter: CounterKind::PlusOnePlusOne,
                    count: 0,
                },
            effect,
            otherwise: None,
        },
    ] = effects
    else {
        return None;
    };
    let EffectSpec::ChangeSourceCounters {
        counter: CounterKind::PlusOnePlusOne,
        amount: ResolutionNumberExpression::Constant(amount),
        maximum: None,
    } = effect.as_ref()
    else {
        return None;
    };
    if converts {
        vizier_content_magic::convert_adapt_program::program(*amount)
    } else {
        vizier_content_magic::adapt_program::program(*amount)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
        ruleset_for_cards,
    };

    pub(crate) fn assertions() {
        malformed_adapt_quantities_are_rejected();
        oracle_costs_quantities_and_reminders_round_trip_typed_ir();
    }

    fn oracle_costs_quantities_and_reminders_round_trip_typed_ir() {
        let rules = default_ruleset().unwrap();
        for (cost, amount, reminder) in [
            (
                "{2}{G}{U}",
                1,
                " (If this creature has no +1/+1 counters on it, put a +1/+1 counter on it.)",
            ),
            (
                "{2}{U}",
                2,
                " (If this creature has no +1/+1 counters on it, put two +1/+1 counters on it.)",
            ),
            (
                "{4}{G}{G}",
                4,
                " (If this creature has no +1/+1 counters on it, put four +1/+1 counters on it.)",
            ),
            ("{0}", 0, ""),
            ("{T}", 12, ""),
        ] {
            let oracle = format!("{cost}: Adapt {amount}.{reminder}");
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000151",
                "name": "Generic Adapt", "layout": "normal", "type_line": "Creature",
                "power": "2", "toughness": "3", "oracle_text": oracle,
                "keywords": ["Adapt"],
            })
            .to_string();
            let compiled =
                compile_json_line(&source, &rules).unwrap_or_else(|e| panic!("{oracle}: {e:?}"));
            assert_eq!(compiled.abilities.len(), 1);
            assert_eq!(
                vizier_content_magic::adapt_program::decode(&compiled.abilities[0].program),
                Some(amount)
            );
            let linked = ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
            let catalog = build_catalog(vec![compiled], &linked).unwrap();
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{oracle}: {:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), oracle);
        }
    }

    fn malformed_adapt_quantities_are_rejected() {
        let rules = default_ruleset().unwrap();
        for oracle in ["{1}: Adapt X.", "{1}: Adapt -1.", "{1}: Adapt 2 extra."] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000151",
                "name": "Generic Near Miss", "layout": "normal", "type_line": "Creature",
                "power": "2", "toughness": "3", "oracle_text": oracle,
            })
            .to_string();
            assert!(compile_json_line(&source, &rules).is_err(), "{oracle}");
        }
    }
}
