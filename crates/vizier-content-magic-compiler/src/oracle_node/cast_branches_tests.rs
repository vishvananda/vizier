//! What a spell or ability costs, and what depends on how it was cast.

use vizier_content_magic::ZoneChangeReasonFilter;
use vizier_rules::{Operation, RestrictionKind};

/// Compiles one made card through the node compiler and its catalog.
fn admit(type_line: &str, text: &str, keywords: &[&str]) -> crate::CompiledCard {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000cb01",
        "name": "Cast Branch Probe",
        "layout": "normal",
        "mana_cost": "{2}",
        "type_line": type_line,
        "oracle_text": text,
        "power": type_line.contains("Creature").then_some("1"),
        "toughness": type_line.contains("Creature").then_some("1"),
        "keywords": keywords,
    }))
    .expect("card source");
    let grammar = crate::OracleGrammarCompiler::shared().expect("grammar");
    let rules = crate::default_ruleset().expect("ruleset");
    let (_, result) = grammar.compile_with_path(&source, &rules);
    let card = result.unwrap_or_else(|_| panic!("{text}: {:?}", grammar.audit_nodes(&source)));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

/// Whether the node compiler gives a card text.
fn refused(type_line: &str, text: &str, keywords: &[&str]) -> bool {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000cb02",
        "name": "Cast Branch Near Miss",
        "layout": "normal",
        "mana_cost": "{2}",
        "type_line": type_line,
        "oracle_text": text,
        "power": type_line.contains("Creature").then_some("1"),
        "toughness": type_line.contains("Creature").then_some("1"),
        "keywords": keywords,
    }))
    .expect("card source");
    let grammar = crate::OracleGrammarCompiler::shared().expect("grammar");
    let rules = crate::default_ruleset().expect("ruleset");
    grammar.compile_with_path(&source, &rules).1.is_err()
}

#[test]
fn exploit_payoffs_keep_their_own_operands() {
    for payoff in [
        "draw two cards.",
        "each opponent sacrifices a creature of their choice.",
        "destroy target creature with power 3 or less.",
    ] {
        let card = admit(
            "Creature — Zombie",
            &format!(
                "Exploit (When this creature enters, you may sacrifice a creature.)\nWhen this creature exploits a creature, {payoff}"
            ),
            &["Exploit"],
        );
        let exploit = card
            .abilities
            .iter()
            .find(|ability| {
                ability.spec.trigger.as_ref().is_some_and(|trigger| {
                    trigger.zone_change_reason == ZoneChangeReasonFilter::ExploitedBySource
                })
            })
            .expect("exploit observation");
        assert_eq!(
            exploit.trigger_captures.as_deref(),
            Some(&[][..]),
            "{payoff}"
        );
    }
    // The engine gives every object input of such a payoff the source, so a
    // payoff that reads the exploited creature cannot take one.
    assert!(refused(
        "Creature — Zombie",
        "Exploit (When this creature enters, you may sacrifice a creature.)\nWhen this creature exploits a creature, you gain life equal to that creature's toughness.",
        &["Exploit"],
    ));
}

#[test]
fn counted_spell_cost_change_keeps_the_count_in_the_condition_program() {
    for text in [
        "Equipment spells you cast cost {1} less to cast for each Ally you control.",
        "Instant and sorcery spells you cast cost {1} less to cast for each creature token you control.",
        "Creature spells you cast cost {1} less to cast for each +1/+1 counter on this creature.",
    ] {
        let card = admit("Creature — Human Ally", text, &[]);
        assert!(
            card.abilities.iter().any(|ability| {
                ability.condition_program.is_some()
                    && ability.program.operations.iter().any(|operation| {
                        matches!(
                            operation,
                            Operation::EmitRestriction {
                                kind: RestrictionKind::SpellCostAdjustmentByCount,
                                ..
                            }
                        )
                    })
            }),
            "{text}"
        );
    }
    // A turn condition is a fact of the restriction, not a second program.
    let guarded = "During your turn, spells you cast cost {1} less to cast for each creature you control with power 4 or greater.";
    assert!(!refused("Creature — Human Ally", guarded, &[]));
    // A count that reads the caster of each spell has no reader.
    let caster =
        "Each artifact spell costs {1} more to cast for each artifact its controller controls.";
    assert!(refused("Creature — Human Ally", caster, &[]));
}

#[test]
fn activation_cost_changes_name_their_payer_objects_class_and_floor() {
    use vizier_content_magic::{
        ActivationClass, ActivationSourceControl, SpellCostPayer, StaticCostModifier,
        StaticGenericCostModification, decode_static_cost_modifier,
    };
    let read = |text: &str| {
        let card = admit("Artifact", text, &[]);
        card.abilities
            .iter()
            .find_map(|ability| {
                if let Ok(StaticCostModifier::ActivationAdjustment {
                    payer,
                    predicate,
                    control,
                    class,
                    modification,
                    ..
                }) = decode_static_cost_modifier(&ability.program)
                {
                    Some((payer, predicate.is_some(), control, class, modification))
                } else {
                    None
                }
            })
            .unwrap_or_else(|| panic!("activation adjustment: {text}"))
    };
    let less = |amount, minimum_total_mana| StaticGenericCostModification::Reduce {
        amount,
        minimum_total_mana,
    };
    assert_eq!(
        read(
            "Activated abilities of creatures you control cost {2} less to activate. This effect can't reduce the mana in that cost to less than one mana."
        ),
        (
            SpellCostPayer::Any,
            true,
            ActivationSourceControl::You,
            ActivationClass::Any,
            less(2, 1)
        )
    );
    assert_eq!(
        read("Activated abilities cost {2} more to activate unless they're mana abilities."),
        (
            SpellCostPayer::Any,
            false,
            ActivationSourceControl::Any,
            ActivationClass::Nonmana,
            StaticGenericCostModification::Increase(2)
        )
    );
    assert_eq!(
        read("Cycling abilities you activate cost {2} less to activate."),
        (
            SpellCostPayer::SourceController,
            false,
            ActivationSourceControl::Any,
            ActivationClass::Cycling,
            less(2, 0)
        )
    );
    assert!(refused(
        "Artifact",
        "Foretelling cards from your hand costs {1} less.",
        &[]
    ));
}

#[test]
fn counted_boast_reduction_requires_its_class_and_count() {
    use vizier_content_magic::{
        ActivationClass, SpellCostPayer, StaticCostModifier, StaticGenericCostModification,
        decode_static_cost_modifier,
    };

    let card = admit(
        "Artifact",
        "Boast abilities you activate cost {1} less to activate for each Dragon you control.",
        &[],
    );
    let ability = card
        .abilities
        .iter()
        .find(|ability| ability.condition_program.is_some())
        .expect("a condition program counts the controlled permanents");
    assert!(matches!(
        decode_static_cost_modifier(&ability.program),
        Ok(StaticCostModifier::ActivationAdjustment {
            class: ActivationClass::Boast,
            payer: SpellCostPayer::SourceController,
            count: Some(_),
            modification: StaticGenericCostModification::Reduce {
                amount: 1,
                minimum_total_mana: 0,
            },
            ..
        })
    ));
    // No counted equip discount, unknown class or missing count marker.
    for tag in [ActivationClass::Equip.operand(), 11, 255] {
        let mut program = ability.program.clone();
        let [
            ..,
            Operation::ConstInt { value, .. },
            Operation::ConstInt { .. },
            Operation::EmitRestriction {
                kind: RestrictionKind::ActivationCostAdjustment,
                ..
            },
            Operation::Return,
        ] = program.operations.as_mut_slice()
        else {
            panic!("missing activation class");
        };
        assert_eq!(*value, ActivationClass::Boast.operand());
        *value = tag;
        assert!(decode_static_cost_modifier(&program).is_err());
    }
    let mut program = ability.program.clone();
    let marker = program
        .operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::EmitRestriction {
                    kind: RestrictionKind::SpellCostAdjustmentByCount,
                    ..
                }
            )
        })
        .unwrap();
    program.operations.drain(marker - 1..=marker);
    assert!(decode_static_cost_modifier(&program).is_err());
}

#[test]
fn a_permanent_reads_whether_it_was_kicked() {
    for (text, keywords) in [
        (
            "Kicker {R}\nTrample, haste\nAt the beginning of the end step, if this creature wasn't kicked, sacrifice it.",
            &["Kicker", "Trample", "Haste"][..],
        ),
        (
            "Kicker {W}{W}\nWhen this creature enters, destroy all lands you control. If it was kicked, destroy all lands instead.",
            &["Kicker"][..],
        ),
    ] {
        admit("Creature — Beast", text, keywords);
    }
}
