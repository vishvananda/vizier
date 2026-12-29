//! The printed, conditioned standing grant and its spell-owned trigger.

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, CastOrigin, Operation, ProhibitedPlayers, SpellAbility, SpellChange,
    SpellFrequency, StandingSpan,
};

use super::context::Lowering;
use super::{CompilePath, condition_frame, frame};

fn printed() -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "8dedb9a7-0afa-4dff-b124-2344c170f11a",
        "name": "Abaddon the Despoiler", "layout": "normal",
        "mana_cost": "{2}{U}{B}{R}",
        "type_line": "Legendary Creature — Astartes Warrior",
        "power": "5", "toughness": "5",
        "keywords": ["Mark of Chaos Ascendant", "Trample"],
        "oracle_text": "Trample\nMark of Chaos Ascendant — During your turn, spells you cast from your hand with mana value X or less have cascade, where X is the total amount of life your opponents have lost this turn."
    })).unwrap()
}

fn active_guard() -> vizier_rules::Program {
    condition_frame::lower(
        &mut Lowering::default(),
        &ir::Condition::PlayerIsActive(ir::PlayerRef::AbilityController),
        condition_frame::Frame {
            slot: "static condition",
            general: true,
            source: true,
            subject_is_source: false,
            step_player: false,
            event_object: false,
            event_object_present: false,
            live: true,
            event_spell: false,
            source_attacked: false,
        },
    )
    .unwrap()
}

#[test]
fn printed_named_grant_keeps_turn_guard_and_linked_cascade() {
    let source = printed();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let primary = card
        .abilities
        .iter()
        .find(|ability| super::spell_trigger_grant::counted_cascade(&ability.program))
        .expect("bounded standing rule");
    assert!(primary.intrinsic);
    assert!(primary.source.contains("Mark of Chaos Ascendant"));
    assert!(primary.display.is_some());
    assert_eq!(primary.condition_program.as_ref(), Some(&active_guard()));
    let decoded = crate::decode_static_restriction(&primary.program).unwrap();
    assert!(
        matches!(decoded, vizier_content_magic::StaticRestriction::SpellRule {
        rule, changes, words, bound: Some(vizier_content_magic::RuleOperand::Counted { .. }), ..
    } if rule.players == ProhibitedPlayers::Controller
        && rule.frequency == SpellFrequency::Every && rule.origin == Some(CastOrigin::Hand)
        && rule.span == StandingSpan::Static && words.is_empty()
        && changes == [SpellChange::GrantAbility(SpellAbility::Cascade)])
    );
    let link = primary.link.expect("printed grant links its companion");
    assert_eq!(link.role, crate::AbilityLinkRole::LinkedReference);
    let companion = card
        .abilities
        .iter()
        .find(|ability| {
            ability.link.is_some_and(|other| {
                other.group == link.group
                    && other.role == vizier_content_magic::GRANTED_SPELL_LINK_ROLE
            })
        })
        .expect("linked cascade trigger");
    assert!(!companion.intrinsic);
    assert!(companion.condition_program.is_none());
    assert!(
        companion
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::Cascade,
                    ..
                }
            ))
    );
    assert_eq!(
        companion.spec.trigger.as_ref().map(|trigger| trigger.event),
        Some(crate::TriggerEventKind::SpellCast)
    );
    assert_eq!(
        companion
            .spec
            .trigger
            .as_ref()
            .map(|trigger| trigger.subject),
        Some(crate::TriggerSubject::Source)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert_eq!(
        rendered.plain_text(&catalog).unwrap(),
        source.oracle_text.unwrap()
    );
}

/// The typed AST, independent of the grammar's treatment of changed wording.
fn standing() -> serde_json::Value {
    serde_json::json!({"kind":"Static", "args": {
        "kind":"Ordinary",
        "affected":{"Objects":{"kind":"Zone","args":{
            "scope":{"Shared":"Stack"}, "kind":"Spell",
            "filter":{"kind":"AllOf","args":[
                {"kind":"Cast","args":{
                    "by":{"kind":"One","args":{"kind":"AbilityController"}},
                    "from":{"Players":{"zone":"Hand", "players":{"kind":"One","args":{"kind":"AbilityController"}}}}
                }},
                {"kind":"Property","args":{"property":"ManaValue", "test":{
                    "kind":"Compare", "args":{"comparison":"LessOrEqual", "value":{
                        "kind":"EventHistory", "args":{"window":"ThisTurn", "measure":"TotalAmount",
                            "event":{"Player":{"event":"LosesLife", "objects":null,
                                "players":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}}}}}
                    }}}
                }}
            ]}
        }}},
        "changes":[{"kind":"GrantAbility","args":{"kind":"Mechanic","args":{
            "mechanic":"Cascade","cost":null,"amount":null,"filter":null
        }}}]
    }})
}

fn conditional(condition: &serde_json::Value, inner: &serde_json::Value) -> ir::Ability {
    serde_json::from_value(serde_json::json!({"kind":"Conditional", "args":{
        "condition":condition, "then":[inner], "otherwise":[]
    }}))
    .unwrap()
}

#[test]
fn bounded_grant_refuses_missing_or_different_guards_and_other_bounds() {
    let active = serde_json::json!({"kind":"PlayerIsActive","args":{"kind":"AbilityController"}});
    let mut strict = standing();
    strict["args"]["affected"]["Objects"]["args"]["filter"]["args"][1]["args"]["test"]["args"]["comparison"] =
        serde_json::json!("Less");
    let cases = [
        serde_json::from_value::<ir::Ability>(standing()).unwrap(),
        conditional(
            &serde_json::json!({"kind":"PlayerIsActive","args":{"kind":"EventSubject"}}),
            &standing(),
        ),
        conditional(&active, &strict),
    ];
    for ability in cases {
        let mut lowering = Lowering::default();
        assert!(frame::lower_ability(&mut lowering, &ability).is_err());
        assert!(!lowering.into_refusals().is_empty());
    }
}
