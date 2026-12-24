//! Spell cost adjustments that carry the shared object predicate
//! (rule 601.2f).

use vizier_content_magic::{
    PermanentType, SpellCostPayer, StaticCostModifier, decode_static_cost_modifier,
};
use vizier_rules::ObjectPredicate;

use super::CompilePath;

fn card(text: &str) -> (CompilePath, Result<crate::CompiledCard, String>) {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let input = super::tests::probe_source("Enchantment", text);
    let (path, card) = grammar.compile_with_path(&input, &rules);
    (path, card.map_err(|error| format!("{error:?}")))
}

struct Accepted {
    text: &'static str,
    payer: SpellCostPayer,
    increase: bool,
    generic: u32,
    words: &'static [&'static str],
}

const fn reduction(text: &'static str, generic: u32) -> Accepted {
    Accepted {
        text,
        payer: SpellCostPayer::SourceController,
        increase: false,
        generic,
        words: &[],
    }
}

#[test]
fn printed_filters_lower_to_one_predicate_adjustment() {
    let cases = [
        reduction("Noncreature spells you cast cost {1} less to cast.", 1),
        reduction(
            "Creature spells with flying you cast cost {1} less to cast.",
            1,
        ),
        reduction("Legendary spells you cast cost {1} less to cast.", 1),
        reduction(
            "Spells you cast from your graveyard cost {1} less to cast.",
            1,
        ),
        Accepted {
            payer: SpellCostPayer::Opponent,
            increase: true,
            ..reduction(
                "Spells your opponents cast that target this enchantment cost {1} more to cast.",
                1,
            )
        },
        reduction(
            "Creature spells you cast with power 4 or greater cost {2} less to cast.",
            2,
        ),
        reduction(
            "Creature spells you cast with mana value 6 or greater cost {2} less to cast.",
            2,
        ),
        Accepted {
            words: &["Demon", "Horror", "Nightmare"],
            ..reduction(
                "Each spell you cast that's a Demon, Horror, or Nightmare costs {1} less to cast.",
                1,
            )
        },
        Accepted {
            payer: SpellCostPayer::Any,
            ..reduction("Spells cost {1} less to cast.", 1)
        },
        Accepted {
            payer: SpellCostPayer::Any,
            ..reduction("Instant and sorcery spells cost {2} less to cast.", 2)
        },
        Accepted {
            payer: SpellCostPayer::Opponent,
            increase: true,
            ..reduction(
                "Noncreature spells your opponents cast with mana value 4 or greater cost {2} more to cast.",
                2,
            )
        },
    ];
    let rules = crate::default_ruleset().unwrap();
    for expected in cases {
        let text = expected.text;
        let (path, compiled) = card(text);
        assert_eq!(path, CompilePath::Node, "{text}: {compiled:?}");
        let compiled = compiled.unwrap();
        let modifier = decode_static_cost_modifier(&compiled.abilities[0].program);
        let Ok(StaticCostModifier::FilteredSpellAdjustment {
            payer,
            words,
            generic,
            increase,
            ..
        }) = modifier
        else {
            panic!("{text}: {modifier:?}");
        };
        assert_eq!(
            (payer, increase, generic),
            (expected.payer, expected.increase, expected.generic),
            "{text}"
        );
        assert_eq!(words.iter().collect::<Vec<_>>(), expected.words, "{text}");
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn the_predicate_is_absent_only_for_every_spell() {
    let predicate = |text: &str| {
        let compiled = card(text).1.unwrap();
        let Ok(StaticCostModifier::FilteredSpellAdjustment { predicate, .. }) =
            decode_static_cost_modifier(&compiled.abilities[0].program)
        else {
            panic!("{text}");
        };
        predicate.cloned()
    };
    assert_eq!(predicate("Spells cost {1} less to cast."), None);
    assert_eq!(
        predicate("Noncreature spells you cast cost {1} less to cast."),
        Some(ObjectPredicate::Not(Box::new(ObjectPredicate::CardTypes(
            PermanentType::Creature.runtime_bit()
        ))))
    );
}

#[test]
fn the_predicate_reads_the_cast_zone_and_the_targets() {
    let predicate = |text: &str| {
        let compiled = card(text).1.unwrap();
        let Ok(StaticCostModifier::FilteredSpellAdjustment { predicate, .. }) =
            decode_static_cost_modifier(&compiled.abilities[0].program)
        else {
            panic!("{text}");
        };
        format!("{predicate:?}")
    };
    let graveyard = predicate("Spells you cast from your graveyard cost {1} less to cast.");
    assert!(
        graveyard.contains("CastFrom { zone: Graveyard, owner: Caster, by: None }"),
        "{graveyard}"
    );
    let targeting =
        predicate("Spells your opponents cast that target this enchantment cost {1} more to cast.");
    assert!(
        targeting.contains("TargetsPermanent(SameObject("),
        "{targeting}"
    );
}

#[test]
fn near_misses_get_no_predicate_adjustment() {
    for text in [
        "The first creature spell you cast each turn costs {2} less to cast.",
        "The second spell you cast each turn costs {2} less to cast.",
        "Minotaur spells you cast cost {B}{R} more to cast.",
        "Noncreature spells cost {1} more to cast except during its controller's turn.",
    ] {
        let (_, compiled) = card(text);
        if let Ok(compiled) = compiled {
            for ability in &compiled.abilities {
                assert!(
                    !matches!(
                        decode_static_cost_modifier(&ability.program),
                        Ok(StaticCostModifier::FilteredSpellAdjustment { .. })
                    ),
                    "{text}"
                );
            }
        }
    }
}

/// Rule 118.7c: the colored units of a reduction stay beside its generic
/// amount. A unit that the cost cannot take reduces generic mana, unless the
/// text says that only colored mana is reduced.
#[test]
fn a_colored_reduction_states_its_units_and_where_the_rest_goes() {
    for (text, spills_into_generic) in [
        ("Minotaur spells you cast cost {B}{R} less to cast.", true),
        (
            "Minotaur spells you cast cost {B}{R} less to cast. This effect reduces only the amount of colored mana you pay.",
            false,
        ),
    ] {
        let (path, compiled) = card(text);
        assert_eq!(path, CompilePath::Node, "{text}: {compiled:?}");
        let compiled = compiled.unwrap();
        assert_eq!(compiled.abilities.len(), 1, "{text}");
        let modifier = decode_static_cost_modifier(&compiled.abilities[0].program);
        let Ok(StaticCostModifier::FilteredSpellAdjustment {
            payer,
            words,
            generic,
            colored,
            increase,
            count,
            ..
        }) = modifier
        else {
            panic!("{text}: {modifier:?}");
        };
        assert_eq!(
            (payer, increase, generic, count),
            (SpellCostPayer::SourceController, false, 0, None),
            "{text}"
        );
        assert_eq!(words.iter().collect::<Vec<_>>(), ["Minotaur"], "{text}");
        assert_eq!(
            colored,
            Some(vizier_content_magic::ColoredCostReduction {
                units: [0, 0, 1, 1, 0],
                spills_into_generic,
            }),
            "{text}"
        );
    }
}

/// Rule 601.2f: "{X} less, where X is this creature's power" takes {1} for
/// each point of power. The condition program reads the power as the cost is
/// determined.
#[test]
fn a_cost_change_by_the_source_power_counts_it() {
    use vizier_rules::{Operation, QueryKind, RestrictionKind};
    let text = "Creature spells you cast cost {X} less to cast, where X is this creature's power.";
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let mut input = super::tests::probe_source("Creature — Beast", text);
    input.power = Some("2".into());
    input.toughness = Some("2".into());
    let (path, compiled) = grammar.compile_with_path(&input, &rules);
    assert_eq!(path, CompilePath::Node, "{compiled:?}");
    let compiled = compiled.unwrap();
    let ability = &compiled.abilities[0];
    let modifier = decode_static_cost_modifier(&ability.program);
    let Ok(StaticCostModifier::FilteredSpellAdjustment {
        payer,
        generic,
        increase,
        count,
        ..
    }) = modifier
    else {
        panic!("{modifier:?}");
    };
    assert_eq!(
        (payer, increase, generic),
        (SpellCostPayer::SourceController, false, 1)
    );
    assert!(count.is_some());
    let condition = ability.condition_program.as_ref().expect("count program");
    assert!(
        condition.operations.iter().any(|operation| matches!(
            operation,
            Operation::Query {
                kind: QueryKind::ObjectPower,
                ..
            }
        )),
        "{condition:?}"
    );
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::EmitRestriction {
            kind: RestrictionKind::SpellCostAdjustmentByCount,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
