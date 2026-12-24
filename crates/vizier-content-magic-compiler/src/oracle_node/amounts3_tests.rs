//! Numbers and player-free amounts: unread inputs, chosen damage sources,
//! removed counters and excess damage. Each read is one register or one
//! query, so no test needs a large board.
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Operation, QueryKind};

use super::CompilePath;
use super::bindings::Scope;
use super::context::Lowering;
use super::values::lower_int;

fn compile(type_line: &str, cost: &str, text: &str) -> (CompilePath, Option<crate::CompiledCard>) {
    let creature = type_line.contains("Creature");
    let mut source = serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000009303", "name":"Tally Keeper",
        "layout":"normal", "mana_cost":cost, "type_line":type_line, "oracle_text":text
    });
    if creature {
        source["power"] = "1".into();
        source["toughness"] = "1".into();
    }
    let source: crate::CardSource = serde_json::from_value(source).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    (path, result.ok())
}

fn lowers(type_line: &str, cost: &str, text: &str) -> crate::CompiledCard {
    let (path, card) = compile(type_line, cost, text);
    assert_eq!(path, CompilePath::Node, "{text}");
    card.unwrap_or_else(|| panic!("{text}"))
}

fn operations(operations: &[Operation], found: &mut dyn FnMut(&Operation)) {
    for operation in operations {
        found(operation);
        for block in vizier_rules::register_flow::blocks(operation) {
            self::operations(block, found);
        }
    }
}

fn has(card: &crate::CompiledCard, matches: impl Fn(&Operation) -> bool) -> bool {
    let mut found = false;
    for ability in &card.abilities {
        operations(&ability.program.operations, &mut |operation| {
            found |= matches(operation);
        });
    }
    found
}

/// The card goes into a catalog that loads.
fn catalogs(card: &crate::CompiledCard) {
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn a_chosen_damage_source_is_bound_at_resolution() {
    for text in [
        "Prevent all damage a source of your choice would deal this turn.",
        "Prevent all damage a red source of your choice would deal this turn.",
    ] {
        let card = lowers("Instant", "{W}", text);
        assert!(has(&card, |operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ChooseDamageSource,
                ..
            }
        )));
    }
}

#[test]
fn excess_damage_reads_the_lethal_damage() {
    // A spell is the source of its own damage, and no object names it.
    let card = lowers(
        "Instant",
        "{2}{R}",
        "Tally Keeper deals 4 damage to target creature. Excess damage is dealt to that creature's controller instead.",
    );
    assert!(has(&card, |operation| matches!(
        operation,
        Operation::Query {
            kind: QueryKind::DamageUntilLethalFromResolving,
            ..
        }
    )));
    // The same damage without the rider asks for no lethal damage.
    let plain = lowers(
        "Instant",
        "{2}{R}",
        "Tally Keeper deals 4 damage to target creature.",
    );
    assert!(!has(&plain, |operation| matches!(
        operation,
        Operation::Query {
            kind: QueryKind::DamageUntilLethalFromResolving,
            ..
        }
    )));
}

#[test]
fn an_announced_x_can_stay_unread() {
    lowers(
        "Creature — Zombie",
        "{1}{B}",
        "{X}{X}{B}: Destroy target nonblack creature with mana value X.",
    );
}

#[test]
fn removed_counters_size_a_later_instruction() {
    lowers(
        "Creature — Spirit",
        "{1}{R}",
        "{1}, Remove X ki counters from Tally Keeper: For each counter removed, Tally Keeper gets +2/+0 until end of turn.",
    );
    // A removal during a resolution sizes a later instruction of it.
    let card = lowers(
        "Artifact",
        "{3}",
        "At the beginning of your first main phase, if this artifact has a charge counter on it, tap it and remove all charge counters from it. Add {C} for each charge counter removed this way.",
    );
    // The count that the removal reads is the number of mana.
    assert!(has(&card, |operation| matches!(
        operation,
        Operation::Query {
            kind: QueryKind::ObjectCounterCount,
            ..
        }
    )));
    // The removal returns how many counters it took.
    assert!(has(&card, |operation| matches!(
        operation,
        Operation::ProposeEventWithResult {
            kind: vizier_rules::ProposalKind::CounterChange,
            ..
        }
    )));
    // The grammar does not read a life gain for each counter removed.
    let (_, card) = compile(
        "Artifact",
        "{3}",
        "At the beginning of your upkeep, remove all charge counters from this artifact. You gain 1 life for each charge counter removed this way.",
    );
    assert!(card.is_none());
}

#[test]
fn a_paid_removal_is_the_announced_x_only_for_its_own_cost_part() {
    let amount = |payment, component| ir::Expr::PaidCountersRemoved { payment, component };
    let read = |part: Option<u32>, expr: &ir::Expr| {
        let mut lowering = Lowering::default();
        lowering.counter_x_part = part;
        let mut scope = Scope {
            variable_x: true,
            ..Scope::default()
        };
        lower_int(&mut lowering, &mut scope, expr).is_ok()
    };
    let paid = ir::PaymentRef::Activation;
    assert!(read(Some(2), &amount(paid.clone(), vec![2])));
    assert!(!read(Some(2), &amount(paid.clone(), vec![1])));
    assert!(!read(Some(2), &amount(paid.clone(), vec![2, 0])));
    assert!(!read(None, &amount(paid.clone(), vec![2])));
    let cast = ir::PaymentRef::Casting { ability: 0 };
    assert!(!read(Some(2), &amount(cast, vec![2])));
    // No removal has been paid for by a resolution payment.
    let resolution = ir::PaymentRef::Resolution(ir::ResultId(1));
    assert!(!read(Some(2), &amount(resolution, vec![0])));
}

#[test]
fn total_power_and_toughness_is_one_number_of_a_candidate() {
    lowers(
        "Instant",
        "{B}",
        "Destroy target creature with total power and toughness 5 or less.",
    );
    // Base power is another read, which the engine does not have.
    let (path, card) = compile(
        "Instant",
        "{B}",
        "Destroy target creature with base power 2 or less.",
    );
    assert!(path != CompilePath::Node || card.is_none());
}

/// "The greatest mana value among creatures they control" is each player's
/// own, so each visit of the loop reads its player's candidates, and then all
/// players choose and sacrifice together (rules 101.4 and 608.2e).
#[test]
fn each_opponent_reads_the_greatest_value_of_their_own_set() {
    for text in [
        "Each opponent sacrifices a creature or planeswalker with the greatest mana value among creatures and planeswalkers they control.",
        "Each opponent sacrifices a creature they control with the greatest power.",
    ] {
        let card = lowers("Instant", "{1}{B}", text);
        let mut visits = 0;
        for ability in &card.abilities {
            operations(&ability.program.operations, &mut |operation| {
                if let Operation::ForEach {
                    operations: visit, ..
                } = operation
                {
                    operations(visit, &mut |read| {
                        visits += usize::from(matches!(read, Operation::AggregateObjects { .. }));
                    });
                }
            });
        }
        assert_eq!(visits, 1, "{text}");
        assert!(
            has(&card, |operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::BatchSacrifice,
                    ..
                }
            )),
            "{text}"
        );
    }
}

/// A described set of players sacrifices as each player of a named set does:
/// each visit reads that player's lands, and only those players are asked.
#[test]
fn the_players_with_the_most_lands_sacrifice_their_own() {
    let card = lowers(
        "Creature — Hellion",
        "{5}{R}{R}",
        "Haste\nWhenever this creature attacks, each player who controls the most lands sacrifices two lands of their choice.",
    );
    assert!(has(&card, |operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::PlayersObjectSelection,
            ..
        }
    )));
}

/// A hexproof quality that no color names is the predicate of one targeting
/// rule, and the marker keyword lets a loss of hexproof take it too (rules
/// 702.11d and 702.11e).
#[test]
fn a_described_hexproof_quality_is_a_targeting_rule() {
    for text in [
        "Lifelink, hexproof from instants",
        "Hexproof from artifacts, creatures, and enchantments",
        "Hexproof from each color",
    ] {
        let card = lowers("Creature — Scout", "{2}{W}", text);
        assert!(
            has(&card, |operation| matches!(
                operation,
                Operation::EmitProhibition {
                    act: vizier_rules::ProhibitedAct::BeTargeted(vizier_rules::TargetedBy {
                        spells: true,
                        abilities: true,
                        opponents: true,
                    }),
                    predicate: Some(_),
                    ..
                }
            )),
            "{text}"
        );
        let marker = crate::GrantedKeyword::HexproofFromDescribed.oracle_name();
        assert!(
            card.card.keywords.iter().any(|name| name == marker),
            "{text}"
        );
        assert!(
            !card.card.keywords.iter().any(|name| name == "Hexproof"),
            "{text}"
        );
    }
}

/// "Spend only red mana on X" of an activation restricts the mana of its one
/// X, as it does for a spell (rule 601.2h).
#[test]
fn an_activation_restricts_the_mana_of_its_x() {
    let card = lowers(
        "Creature — Dragon",
        "{6}{R}{R}{R}",
        "Flying\n{X}, {T}: This creature deals X damage to target creature. Spend only red mana on X.",
    );
    let red = crate::ManaKindSet::from_kinds([crate::ManaKind::Red]);
    assert!(
        card.abilities
            .iter()
            .any(|ability| { ability.spec.variable_mana_requirement == Some(red) })
    );
}

/// "The damage can't be prevented" on a spell's last damage is a rule for
/// the time of its resolution (rule 615.12).
#[test]
fn unpreventable_spell_damage_forbids_prevention_while_it_resolves() {
    let card = lowers(
        "Instant",
        "{2}{R}{R}",
        "Tally Keeper deals 4 damage to target creature. The damage can't be prevented.",
    );
    assert!(
        card.abilities.iter().any(|ability| {
            format!("{:?}", ability.program).contains("ForbidOwnDamagePrevention")
        })
    );
}

/// "When you cast this spell, you gain X life" reads the X that the spell
/// announced (rules 107.3a and 603.6).
#[test]
fn a_cast_trigger_reads_the_announced_x_of_its_spell() {
    let card = lowers(
        "Creature — Hydra",
        "{X}{G}{U}",
        "When you cast this spell, you gain X life.",
    );
    assert!(
        card.abilities
            .iter()
            .any(|ability| { format!("{:?}", ability.program).contains("SpellAnnouncedX") })
    );
}

/// The spell of its own cast trigger is one input for the X that it gains and
/// for the X that counts its copies (rules 107.3i and 603.2).
#[test]
fn an_own_cast_trigger_binds_its_spell_once() {
    for text in [
        "When you cast this spell, you gain X life.",
        "When you cast this spell, copy it X times. You may choose new targets for the copies.\n\
         Tally Keeper deals 1 damage to target creature.",
    ] {
        catalogs(&lowers("Instant", "{X}{R}", text));
    }
}

/// "Hexproof from activated and triggered abilities" keeps out the abilities
/// of opponents and no spell (rule 702.11d).
#[test]
fn hexproof_from_abilities_is_a_targeting_rule() {
    let card = lowers(
        "Creature — Drake",
        "{1}{U}",
        "Hexproof from activated and triggered abilities",
    );
    assert!(
        card.abilities
            .iter()
            .any(|ability| { format!("{:?}", ability.program).contains("spells: false") })
    );
}

/// "If X is 5 or more, this spell can't be countered and the damage can't be
/// prevented": both rules read the X of the spell (rules 107.3a and 615.12).
#[test]
fn a_condition_on_x_guards_both_rules_of_a_spell() {
    let card = lowers(
        "Sorcery",
        "{X}{R}",
        "Tally Keeper deals X damage to any target.\nIf X is 5 or more, this spell can't be countered and the damage can't be prevented.",
    );
    // The static rule holds only while the condition reads enough (rule
    // 604.3).
    assert!(card.abilities.iter().any(|ability| {
        ability.condition_program.as_ref().is_some_and(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: vizier_rules::QueryKind::SpellAnnouncedX,
                        ..
                    }
                )
            })
        })
    }));
    assert!(has(&card, |operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: vizier_rules::ActionKind::ForbidOwnDamagePrevention,
            ..
        }
    )));
}

/// An entry trigger reads the X that the permanent keeps from its spell, also
/// with a condition on the trigger (rules 107.3m and 400.7d).
#[test]
fn an_entry_trigger_reads_the_x_that_the_permanent_keeps() {
    let card = lowers(
        "Legendary Creature — Treefolk",
        "{4}{G}{G}",
        "Kicker {X}\nWhen Tally Keeper enters, if it was kicked, create X 1/1 green Saproling creature tokens.",
    );
    assert!(has(&card, |operation| matches!(
        operation,
        Operation::Query {
            kind: vizier_rules::QueryKind::SpellAnnouncedX,
            ..
        }
    )));
}

/// The hands of the opponents and the top cards of every library are rules of
/// their own (rule 401.5).
#[test]
fn shared_reveals_are_rules_of_their_own() {
    for (text, expected) in [
        (
            "Your opponents play with their hands revealed.",
            vizier_content_magic::StaticRestriction::OpponentsHandsRevealed,
        ),
        (
            "Players play with the top card of their libraries revealed.",
            vizier_content_magic::StaticRestriction::PlayersTopCardsRevealed,
        ),
    ] {
        let card = lowers("Enchantment", "{U}", text);
        assert!(
            card.abilities.iter().any(|ability| {
                vizier_content_magic::decode_static_restriction(&ability.program)
                    == Ok(expected.clone())
            }),
            "{text}"
        );
    }
}

/// "Whenever enchanted player casts a spell" observes the casts of the
/// player that the Aura enchants (rule 303.4).
#[test]
fn a_cast_trigger_can_observe_the_enchanted_player() {
    let card = lowers(
        "Enchantment — Aura Curse",
        "{2}{B}",
        "Enchant player\nWhenever enchanted player casts a spell, put a spite counter on this Aura.",
    );
    assert!(card.abilities.iter().any(|ability| {
        ability.spec.trigger.as_ref().is_some_and(|trigger| {
            trigger.controller_scope == crate::TriggerControllerScope::AttachedController
        })
    }));
}
