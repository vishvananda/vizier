//! A draw that a rule replaces with a short body (rules 121.6 and 614.11).

use super::NodeAbility;
use super::context::Lowering;
use crate::StaticRestriction;
use oracle_ir_grammar::model::ir;
use serde_json::{Value, json};
use vizier_rules::{DrawRule, DrawRulePlayer, DrawRuleStep, ProtectedPlayers, RestrictionKind};

fn you() -> Value {
    json!({"kind":"One","args":{"kind":"AbilityController"}})
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "each caller builds the value for one call"
)]
fn effect(result: u32, kind: &str, args: Value) -> Value {
    json!({"kind":"Effect","args":{"result":result,"operation":{"kind":kind,"args":args}}})
}

fn cancel(result: u32) -> Value {
    effect(result, "ModifyEvent", json!({"change":"Cancel"}))
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "each caller builds the value for one call"
)]
fn draw(result: u32, players: Value, count: i64) -> Value {
    effect(
        result,
        "Draw",
        json!({"players":players,"amount":{"kind":"Constant","args":count}}),
    )
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "each caller builds the value for one call"
)]
fn replacement(players: Value, instructions: Value) -> Value {
    json!({"kind":"Replacement","args":{
        "active":"Battlefield",
        "event":{"Player":{"event":"Draw","players":players}},
        "body":{"instructions":instructions}
    }})
}

fn lowered(value: Value) -> Option<DrawRule> {
    let ability: ir::Ability = serde_json::from_value(value).expect("ability");
    let Ok(NodeAbility::Static(node)) =
        super::replacement::lower_replacement(&mut Lowering::default(), &ability)
    else {
        return None;
    };
    match crate::decode_static_restriction(&node.program) {
        Ok(StaticRestriction::DrawRule(rule)) => Some(*rule),
        other => panic!("not a draw rule: {other:?}"),
    }
}

#[test]
fn two_cards_in_place_of_one_keep_the_player_and_the_count() {
    let rule =
        lowered(replacement(you(), json!([cancel(0), draw(1, you(), 2)]))).expect("a draw rule");
    assert_eq!(
        rule,
        DrawRule {
            players: ProtectedPlayers::Controller,
            optional: false,
            except_first_in_draw_step: false,
            first_each_turn: false,
            steps: vec![DrawRuleStep::Draw { count: 2 }],
        }
    );
}

#[test]
fn a_skip_for_every_player_has_no_step() {
    let rule =
        lowered(replacement(json!({"kind":"All"}), json!([cancel(0)]))).expect("a draw rule");
    assert_eq!(
        rule,
        DrawRule {
            players: ProtectedPlayers::Each,
            optional: false,
            except_first_in_draw_step: false,
            first_each_turn: false,
            steps: Vec::new(),
        }
    );
}

#[test]
fn life_loss_follows_the_draws_in_printed_order() {
    let lose = effect(
        2,
        "LoseLife",
        json!({"players":you(),"amount":{"kind":"Constant","args":1}}),
    );
    let rule = lowered(replacement(
        you(),
        json!([cancel(0), draw(1, you(), 2), lose]),
    ))
    .expect("a draw rule");
    assert_eq!(
        rule.steps,
        [
            DrawRuleStep::Draw { count: 2 },
            DrawRuleStep::LoseLife {
                player: DrawRulePlayer::Controller,
                amount: 1,
            },
        ]
    );
}

#[test]
fn a_choice_against_the_plain_draw_is_optional() {
    let choose = effect(
        1,
        "ChooseAction",
        json!({"actor":you(),"villainous":false,"options":[
            {"kind":"Program","args":{"instructions":[]}},
            {"kind":"Program","args":{"instructions":[draw(2, you(), 1)]}}
        ]}),
    );
    let rule =
        lowered(replacement(you(), json!([cancel(0), choose.clone()]))).expect("a draw rule");
    assert!(rule.optional);
    assert!(rule.steps.is_empty());
    // Without a cancel, the choice adds to the draw.
    assert_eq!(lowered(replacement(you(), json!([choose]))), None);
}

#[test]
fn near_misses_refuse() {
    // No cancel: the body happens in addition to the draw.
    assert_eq!(
        lowered(replacement(you(), json!([draw(1, you(), 2)]))),
        None
    );
    // A second cancel.
    assert_eq!(
        lowered(replacement(
            you(),
            json!([cancel(0), cancel(1), draw(2, you(), 2)])
        )),
        None
    );
    // A count that the event names, not a constant.
    let that_many = effect(
        1,
        "Draw",
        json!({"players":you(),"amount":{"kind":"EventAmount"}}),
    );
    assert_eq!(
        lowered(replacement(you(), json!([cancel(0), that_many]))),
        None
    );
    // A player that the body can't name.
    assert_eq!(
        lowered(replacement(
            you(),
            json!([cancel(0), draw(1, json!({"kind":"All"}), 2)])
        )),
        None
    );
    // An instruction that is not a step: a draw of no cards.
    assert_eq!(
        lowered(replacement(you(), json!([cancel(0), draw(1, you(), 0)]))),
        None
    );
}

#[test]
fn a_rule_can_leave_the_first_draw_of_a_draw_step() {
    let except_first = |instructions| {
        let mut value = replacement(you(), instructions);
        value["args"]["event"]["Player"]["event"] = "DrawExceptFirstInDrawStep".into();
        lowered(value)
    };
    assert_eq!(
        except_first(json!([cancel(0), draw(1, you(), 2)])),
        Some(DrawRule {
            players: ProtectedPlayers::Controller,
            optional: false,
            except_first_in_draw_step: true,
            first_each_turn: false,
            steps: vec![DrawRuleStep::Draw { count: 2 }],
        })
    );
    // A rule that replaces the draw cancels it.
    assert_eq!(except_first(json!([draw(0, you(), 2)])), None);
}

#[test]
fn operands_hold_the_whole_rule() {
    let rule = DrawRule {
        players: ProtectedPlayers::Opponents,
        optional: true,
        except_first_in_draw_step: false,
        first_each_turn: false,
        steps: vec![
            DrawRuleStep::Draw { count: 3 },
            DrawRuleStep::LoseLife {
                player: DrawRulePlayer::Drawing,
                amount: 4,
            },
            DrawRuleStep::SourceCounters {
                counter: 2,
                amount: 5,
            },
            DrawRuleStep::WinGame,
        ],
    };
    let program = super::mechanic_cast::restriction(RestrictionKind::ReplaceDraw, &rule.operands());
    assert_eq!(
        crate::decode_static_restriction(&program),
        Ok(StaticRestriction::DrawRule(Box::new(rule.clone())))
    );
    let mut operands = rule.operands();
    operands.pop();
    assert_eq!(DrawRule::from_operands(&operands), None);
    let mut operands = rule.operands();
    operands[0] = 0;
    assert_eq!(DrawRule::from_operands(&operands), None);
}

#[test]
fn a_spell_names_itself_for_the_creatures_dealt_damage_this_way() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "Node Probe deals 3 damage to any target. If a creature dealt damage this way would die this turn, exile it instead.";
    let (path, card) =
        compiler.compile_with_path(&super::tests::probe_source("Sorcery", text), &rules);
    assert_eq!(path, super::CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert!(card.abilities.iter().any(|ability| {
        ability.program.operations.iter().any(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::ConstCapturedRule {
                    value: vizier_rules::CapturedRuleKind::ExileDamagedBySourceInsteadOfDying,
                    ..
                }
            )
        })
    }));
    // A later instruction deals damage that is not dealt "this way".
    let text = "Node Probe deals 3 damage to any target. If a creature dealt damage this way would die this turn, exile it instead. Node Probe deals 1 damage to you.";
    let (_, card) =
        compiler.compile_with_path(&super::tests::probe_source("Sorcery", text), &rules);
    assert!(card.is_err(), "{card:?}");
    // The ability of a permanent can have dealt other damage this turn.
    let text = "When this creature enters, it deals 3 damage to any target. If a creature dealt damage this way would die this turn, exile it instead.";
    let (_, card) =
        compiler.compile_with_path(&super::tests::probe_source("Creature", text), &rules);
    assert!(card.is_err(), "{card:?}");
}

#[test]
fn a_created_change_of_damage_to_a_permanent_or_player_has_every_recipient() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    // The second wording is a Saga chapter, as on its printed card.
    for (type_line, text) in [
        (
            "Instant",
            "Each time target permanent would deal damage to a permanent or player this turn, it deals double that damage to that permanent or player instead.",
        ),
        (
            "Enchantment \u{2014} Saga",
            "I \u{2014} Discard your hand.\nII \u{2014} Draw two cards.\nIII \u{2014} If a red source you control would deal damage to a permanent or player this turn, it deals that much damage plus 2 to that permanent or player instead.",
        ),
    ] {
        let (path, card) =
            compiler.compile_with_path(&super::tests::probe_source(type_line, text), &rules);
        assert_eq!(path, super::CompilePath::Node, "{text}: {card:?}");
        assert!(card.is_ok(), "{text}: {card:?}");
    }
}

#[test]
fn an_entry_counter_choice_declares_its_kinds_and_how_many() {
    use vizier_content_magic::CounterKind;
    use vizier_content_magic::entry_counter_choice::{EntryCounterChoice, decode};

    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "This creature enters with your choice of two different counters on it from among menace, deathtouch, and lifelink.";
    let mut source = super::tests::probe_source("Creature", text);
    source.power = Some("2".into());
    source.toughness = Some("2".into());
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{card:?}");
    let choice = card
        .unwrap()
        .abilities
        .iter()
        .find_map(|ability| decode(&ability.program).unwrap())
        .unwrap();
    assert_eq!(
        choice,
        EntryCounterChoice {
            count: 2,
            kinds: [CounterKind::Menace, CounterKind::Deathtouch],
            third: Some(CounterKind::Lifelink),
        }
    );
    // Each selection of two leaves one kind out, and riot multiplies them.
    assert_eq!(
        choice.chosen(0).collect::<Vec<_>>(),
        [CounterKind::Deathtouch, CounterKind::Lifelink]
    );
    assert_eq!(choice.declaration(0).maximum, 2);
    assert_eq!(choice.declaration(1).maximum, 5);
    // Two counters of one choice between two kinds is another effect.
    let text = "This creature enters with your choice of two counters on it from among flying counters and lifelink counters.";
    let mut source = super::tests::probe_source("Creature", text);
    source.power = Some("2".into());
    source.toughness = Some("2".into());
    let (_, card) = compiler.compile_with_path(&source, &rules);
    assert!(card.is_err(), "{card:?}");
}

#[test]
fn a_creature_that_would_die_is_exiled_by_the_stated_rule() {
    use vizier_rules::CapturedRuleKind as Rule;

    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let compile = |text: &str| {
        compiler.compile_with_path(&super::tests::probe_source("Sorcery", text), &rules)
    };
    for (text, expected) in [
        (
            "If a creature would die this turn, exile it instead.",
            Rule::ExileDyingCreatures,
        ),
        (
            "If a creature an opponent controls would die this turn, exile it instead.",
            Rule::ExileDyingOpposingCreatures,
        ),
        (
            "Node Probe deals 1 damage to each creature and each planeswalker. If a permanent dealt damage this way would die this turn, exile it instead.",
            Rule::ExilePermanentsDamagedBySourceInsteadOfDying,
        ),
    ] {
        let (path, card) = compile(text);
        assert_eq!(path, super::CompilePath::Node, "{card:?}");
        assert!(
            card.unwrap().abilities.iter().any(|ability| {
                ability.program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        vizier_rules::Operation::ConstCapturedRule { value, .. }
                            if *value == expected
                    )
                })
            }),
            "{text}"
        );
    }
    let (_, card) = compile("If a creature you control would die this turn, exile it instead.");
    assert!(card.is_err(), "{card:?}");
}

#[test]
fn a_creature_that_would_die_goes_to_the_stated_end_of_its_library() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let compile = |end: &str| {
        let text = format!("If this creature would die, {end} instead.");
        let mut source = super::tests::probe_source("Creature", &text);
        source.power = Some("2".into());
        source.toughness = Some("2".into());
        compiler.compile_with_path(&source, &rules)
    };
    for (end, bottom) in [
        ("put it on top of its owner's library", false),
        ("put it on the bottom of its owner's library", true),
    ] {
        let (path, card) = compile(end);
        assert_eq!(path, super::CompilePath::Node, "{card:?}");
        assert!(card.unwrap().abilities.iter().any(|ability| {
            crate::decode_static_restriction(&ability.program)
                == Ok(crate::StaticRestriction::DyingSourceToLibrary { bottom })
        }));
    }
    // A shuffle is a random step that a zone move does not have.
    let (_, card) = compile("shuffle it into its owner's library");
    assert!(card.is_err(), "{card:?}");
}

#[test]
fn an_extra_die_that_ignores_the_lowest_roll_is_a_static_rule() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "If you would roll one or more dice, instead roll that many dice plus one and ignore the lowest roll.";
    let mut source = super::tests::probe_source("Creature", text);
    source.power = Some("1".into());
    source.toughness = Some("1".into());
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{card:?}");
    assert!(card.unwrap().abilities.iter().any(|ability| {
        crate::decode_static_restriction(&ability.program)
            == Ok(crate::StaticRestriction::RollExtraDie)
    }));
}
