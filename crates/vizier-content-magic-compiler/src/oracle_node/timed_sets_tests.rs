//! A rule that a resolving effect states for a set of permanents that a
//! description gives (rule 611.2c), and the identities that stay fixed.

use crate::gather::Gather as _;
use vizier_content_magic::{
    AbilityLinkRole, DefinitionCatalog, StaticOperation, decode_static_operation,
};
use vizier_rules::{
    ActionKind, CapturedRuleKind, ContributionKind, DurationCondition, DurationKind,
    DurationObject, LiveRule, LiveWindow, ObjectStateFact, Operation, ProhibitedAct,
    RestrictionKind, SpellChange, StandingSpan,
};

use super::CompilePath;
use super::context::NodeCapability;

fn catalog(type_line: &str, text: &str) -> DefinitionCatalog {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = super::tests::probe_source(type_line, text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
}

fn live_rules(catalog: &DefinitionCatalog) -> Vec<(LiveRule, LiveWindow)> {
    catalog
        .programs
        .iter()
        .filter_map(|program| match decode_static_operation(program) {
            Ok(StaticOperation::RuleMatching {
                act: ProhibitedAct::Live(rule, window),
                ..
            }) => Some((rule, window)),
            _ => None,
        })
        .gather()
}

#[test]
fn a_described_set_keeps_a_live_rule() {
    use LiveRule as Rule;
    use LiveWindow as Window;
    for (type_line, text, rule, window) in [
        (
            "Instant",
            "Creatures can't attack this turn.",
            Rule::CantAttack,
            Window::Lasting,
        ),
        (
            "Artifact",
            "{T}: Each creature attacks this turn if able.",
            Rule::AttacksIfAble,
            Window::Lasting,
        ),
        (
            "Sorcery",
            "Each creature your opponents control blocks this turn if able.",
            Rule::BlocksIfAble,
            Window::Lasting,
        ),
        (
            "Sorcery",
            "Creatures target opponent controls don't untap during their next untap step.",
            Rule::DoesNotUntap,
            Window::NamedPlayerUntapStep,
        ),
        (
            "Instant",
            "During target player's next turn, creatures that player controls attack you if able.",
            Rule::AttacksControllerIfAble,
            // The duration of the effect holds the turn.
            Window::Lasting,
        ),
        (
            "Instant",
            "Creatures you control can't be blocked this turn.",
            Rule::CantBeBlocked,
            Window::Lasting,
        ),
        (
            "Creature — Gargoyle",
            "{1}{W}: Creatures you control with defender can attack this turn as though they didn't have defender.",
            Rule::IgnoresDefender,
            Window::Lasting,
        ),
    ] {
        assert_eq!(
            live_rules(&catalog(type_line, text)),
            [(rule, window)],
            "{text}"
        );
    }
}

/// A target is an identity that the effect fixes, so the permanent keeps the
/// rule itself.
#[test]
fn a_fixed_identity_keeps_a_captured_rule() {
    let found = catalog("Instant", "Target creature can't attack this turn.");
    assert_eq!(live_rules(&found), []);
    assert!(found.programs.iter().any(|program| {
        program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ConstCapturedRule {
                    value: CapturedRuleKind::CantAttack,
                    ..
                }
            )
        })
    }));
}

#[test]
fn a_rule_about_its_holder_is_granted_to_fixed_permanents() {
    let found = catalog(
        "Sorcery",
        "Until end of turn, each creature you control gets +2/+2 and gains trample and \"This creature can't be blocked by more than one creature.\"",
    );
    assert!(found.programs.iter().any(|program| matches!(
        decode_static_operation(program),
        Ok(StaticOperation::GrantAbility { .. })
    )));
}

/// Rules 611.2c and 613.4c: a granted change of power and toughness is an
/// ability of its recipient.
#[test]
fn a_granted_pump_is_an_ability_of_its_recipient() {
    let found = catalog(
        "Instant",
        "Until end of turn, target creature gains \"Other creatures you control get +1/+1.\"",
    );
    assert!(found.programs.iter().any(|program| matches!(
        program.operations.as_slice(),
        [
            Operation::ConstInt { value: 1, .. },
            Operation::ConstInt { value: 1, .. },
            Operation::EmitContribution {
                kind: ContributionKind::ModifyPowerToughness,
                ..
            },
            Operation::Return,
        ]
    )));
    assert!(found.programs.iter().any(|program| matches!(
        decode_static_operation(program),
        Ok(StaticOperation::GrantAbility { .. })
    )));
}

#[test]
fn a_larger_static_ability_is_granted_to_another_permanent() {
    let text = "Until end of turn, target creature gains \"Other creatures you control get +1/+1 and have flying.\"";
    let audits = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .audit_nodes(&super::tests::probe_source("Instant", text))
        .unwrap();
    assert!(
        audits.iter().all(super::AbilityAudit::admitted),
        "{audits:?}"
    );
}

/// One permanent that the ability names phases out, in an activated and in a
/// triggered program.
#[test]
fn a_named_permanent_phases_out() {
    for text in [
        "{U}{U}: This creature phases out.",
        "At the beginning of your end step, this creature phases out.",
    ] {
        let found = catalog("Creature — Illusion", text);
        assert!(
            found.programs.iter().any(|program| {
                program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: ActionKind::Phasing,
                            ..
                        }
                    )
                })
            }),
            "{text}"
        );
    }
}

/// Every duration that a program builds, also inside a loop over players.
fn durations(found: &vizier_content_magic::DefinitionCatalog) -> Vec<DurationKind> {
    fn collect(operations: &[Operation], found: &mut Vec<DurationKind>) {
        for operation in operations {
            if let Operation::ConstDuration { value, .. } = operation {
                found.push(value.clone());
            }
            for block in vizier_rules::register_flow::blocks(operation) {
                collect(block, found);
            }
        }
    }
    let mut durations = Vec::new();
    for program in &found.programs {
        collect(&program.operations, &mut durations);
    }
    durations
}

#[test]
fn a_duration_names_its_end() {
    assert_eq!(
        durations(&catalog(
            "Sorcery",
            "Each opponent can't cast instant or sorcery spells during that player's next turn.",
        )),
        [DurationKind::DuringNextTurn { capture: 1 }]
    );
    assert_eq!(
        durations(&catalog(
            "Creature — Merfolk",
            "{T}: Gain control of target creature for as long as that creature is enchanted.",
        )),
        [DurationKind::WhileConditions(vec![
            DurationCondition::ObjectInState {
                object: DurationObject::Affected,
                fact: ObjectStateFact::Enchanted,
            }
        ])]
    );
}

#[test]
fn a_block_requirement_keeps_its_condition() {
    for text in [
        "Enchant creature\nAs long as there are seven or more cards in your graveyard, all creatures able to block enchanted creature do so.",
        "Enchant creature\nAs long as there are seven or more cards in your graveyard, enchanted creature must be blocked if able.",
    ] {
        let found = catalog("Enchantment — Aura", text);
        let conditioned = found.abilities.iter().any(|ability| {
            ability.static_contributions.iter().any(|contribution| {
                contribution.condition.is_some()
                    && matches!(
                        found
                            .program(contribution.program)
                            .map(decode_static_operation),
                        Some(Ok(StaticOperation::MustBeBlockedByAllAble
                            | StaticOperation::MustBeBlockedIfAble
                            // Each creature must block the one that the
                            // Aura is attached to (rule 509.1c).
                            | StaticOperation::RequiredBlockers { each: true, .. }))
                    )
            })
        });
        assert!(conditioned, "{text}");
    }
}

#[test]
fn each_grant_of_a_group_is_its_own_ability() {
    let found = catalog(
        "Enchantment",
        "Creatures you control have \"{T}: Add {G}.\" and \"{T}: You gain 1 life.\"",
    );
    let granters = found
        .abilities
        .iter()
        .filter(|ability| {
            ability.static_contributions.iter().any(|contribution| {
                matches!(
                    found
                        .program(contribution.program)
                        .map(decode_static_operation),
                    Some(Ok(StaticOperation::GrantAbility { .. }))
                )
            })
        })
        .count();
    assert_eq!(granters, 2);
}

#[test]
fn a_quoted_trigger_of_two_events_grants_an_ability_for_each() {
    let found = catalog(
        "Instant",
        "Until end of turn, target creature gains \"Whenever this creature deals combat damage to a player or planeswalker, draw a card.\"",
    );
    let granted = found
        .programs
        .iter()
        .filter(|program| {
            matches!(
                decode_static_operation(program),
                Ok(StaticOperation::GrantAbility { .. })
            )
        })
        .count();
    assert!(granted >= 2);
}

#[test]
fn a_spell_rule_of_this_turn_stands_for_each_spell() {
    for (text, change) in [
        (
            "Creature spells you cast this turn can't be countered.",
            SpellChange::CantBeCountered,
        ),
        (
            "Instant and sorcery spells you cast this turn cost {2} less to cast.",
            SpellChange::ReduceGeneric(2),
        ),
    ] {
        let found = catalog("Sorcery", text);
        let stated = found
            .programs
            .iter()
            .flat_map(|program| program.operations.iter())
            .any(|operation| {
                matches!(
                    operation,
                    Operation::ChangeSpell { next: Some(next), changes, .. }
                        if next.standing.is_some_and(|standing| {
                            standing.span == StandingSpan::ThisTurn
                        }) && *changes == [change.clone()]
                )
            });
        assert!(stated, "{text}");
    }
}

#[test]
fn each_member_of_a_set_keeps_its_own_counter_interval() {
    let found = catalog(
        "Creature — Elemental",
        "Whenever this creature deals combat damage to a player, you may choose any number of target lands you control and put an awakening counter on each of them. Each of those lands is an 8/8 green Elemental creature for as long as it has an awakening counter on it. They're still lands.",
    );
    assert!(found.programs.iter().any(|program| {
        program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::ForEach { .. }))
    }));
}

#[test]
fn a_granted_trigger_keeps_its_delayed_ability_linked() {
    for text in [
        "Target creature you control gains myriad until end of turn.",
        "Until end of turn, target creature gains \"Whenever this creature deals combat damage to a creature, destroy that creature at end of combat.\"",
    ] {
        let found = catalog("Instant", text);
        let linked = |role| {
            found
                .abilities
                .iter()
                .filter(|ability| ability.link.is_some_and(|link| link.role == role))
                .count()
        };
        assert_eq!(linked(AbilityLinkRole::LinkedReference), 1, "{text}");
        assert!(found.abilities.len() >= 3, "{text}");
    }
}

#[test]
fn phasing_prohibitions_reach_their_owners() {
    for (type_line, text) in [
        ("Enchantment", "Permanents can't phase in."),
        (
            "Instant",
            "Until your next upkeep, target permanent can't phase out.",
        ),
    ] {
        let found = catalog(type_line, text);
        let stated = found.programs.iter().any(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::EmitRestriction {
                        kind: RestrictionKind::CantPhaseIn | RestrictionKind::CantPhaseOut,
                        ..
                    }
                )
            })
        });
        assert!(stated, "{text}");
    }
    // Nothing records the permanents that an instruction phased out.
    let text = "Each creature target opponent controls phases out. Until the end of your next turn, they can't phase in.";
    let found = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .audit_nodes(&super::tests::probe_source("Sorcery", text))
        .unwrap();
    assert!(
        found
            .iter()
            .flat_map(|ability| &ability.refusals)
            .any(|refusal| {
                refusal.capability
                    == NodeCapability::Engine(
                        "record of the objects that an earlier instruction affected",
                    )
            }),
        "{found:?}"
    );
}

#[test]
fn a_cascade_rule_links_the_trigger_that_each_spell_gains() {
    for (type_line, text) in [
        (
            "Creature — Lizard",
            "Instant and sorcery spells you cast from your hand have cascade.",
        ),
        (
            "Creature — Wurm",
            "Enchantment spells you cast from your hand have cascade.",
        ),
    ] {
        let found = catalog(type_line, text);
        assert!(
            found.abilities.iter().any(|ability| ability
                .link
                .is_some_and(|link| link.role == vizier_content_magic::GRANTED_SPELL_LINK_ROLE)),
            "{text}"
        );
    }
}
