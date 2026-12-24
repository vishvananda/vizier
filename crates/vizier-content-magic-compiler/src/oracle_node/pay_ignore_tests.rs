//! Printed ignore permissions and their independent typed operands.
use super::CompilePath;
use oracle_ir_grammar::model::ir;
use vizier_rules::{Operation, RestrictionKind};

fn source(id: &str, name: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": id, "name": name, "layout": "normal", "mana_cost": "{1}{U}",
        "type_line": "Enchantment — Aura", "keywords": ["Enchant"], "oracle_text": text
    }))
    .unwrap()
}

#[test]
fn pay_ignore_printed_programs_and_display() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (id, name, text, sacrifice) in [
        (
            "820ba630-c543-491c-8c77-ada69b01c79d",
            "Lost in Thought",
            "Enchant creature\nEnchanted creature can't attack or block, and its activated abilities can't be activated. Its controller may exile three cards from their graveyard for that player to ignore this effect until end of turn.",
            false,
        ),
        (
            "f4ff3efb-c9ed-4451-a7f2-5ff52ffb6cab",
            "Volrath's Curse",
            "Enchant creature\nEnchanted creature can't attack or block, and its activated abilities can't be activated. That creature's controller may sacrifice a permanent of their choice for that player to ignore this effect until end of turn.\n{1}{U}: Return this Aura to its owner's hand.",
            true,
        ),
    ] {
        let input = source(id, name, text);
        let (path, result) = compiler.compile_with_path(&input, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[1];
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::EmitRestriction {
                kind: RestrictionKind::AllowControllerIgnoreAttachedRestrictions,
                ..
            }
        )));
        let [crate::EffectSpec::StaticSelectedPermanentEffects { effects, .. }] =
            ability.spec.effects.as_slice()
        else {
            panic!("missing attached effects")
        };
        assert!(effects.contains(
            &crate::StaticPermanentEffect::AllowControllerIgnoreAttachedRestrictions { sacrifice }
        ));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

fn ability() -> ir::Ability {
    serde_json::from_value(serde_json::json!({
        "kind":"PayToIgnore", "args": {
            "subjects":{"Objects":{"kind":"One","args":{"kind":"AttachedTo","args":{"kind":"Source"}}}},
            "payer":{"kind":"ControllerOf","args":{"kind":"AttachedTo","args":{"kind":"Source"}}},
            "rules":{"kind":"List","args":[
                {"kind":"Term","args":{"family":"PermanentRule","form":"CantAttack","operands":[]}},
                {"kind":"Term","args":{"family":"PermanentRule","form":"CantBlock","operands":[]}},
                {"kind":"Term","args":{"family":"PermanentRule","form":"AbilitiesCantBeActivated","operands":[]}}]},
            "cost":{"parts":[{"Sacrifice":{"objects":{"kind":"Zone","args":{"kind":"Permanent","scope":{"Shared":"Battlefield"},"filter":{"kind":"Any"}}},"choose":{"Exactly":{"kind":"Constant","args":1}}}}]},
            "until":"EndOfTurn"
        }
    })).unwrap()
}

fn accepted(ability: &ir::Ability) -> bool {
    let mut lowering = super::context::Lowering::default();
    lowering.host = Some(super::context::Host::Typed(crate::PermanentType::Creature));
    super::frame::lower_ability(&mut lowering, ability).is_ok()
}

#[test]
fn pay_ignore_refuses_unbound_operands_and_duration() {
    let original = ability();
    assert!(accepted(&original));
    let mut changed = original.clone();
    if let ir::Ability::PayToIgnore { payer, .. } = &mut changed {
        *payer = Some(ir::PlayerRef::AbilityController);
    }
    assert!(!accepted(&changed));
    let mut changed = original.clone();
    if let ir::Ability::PayToIgnore { rules, .. } = &mut changed {
        **rules = ir::Operand::List(vec![]);
    }
    assert!(!accepted(&changed));
    let mut changed = original.clone();
    if let ir::Ability::PayToIgnore { until, .. } = &mut changed {
        *until = ir::Duration::EndOfCombat;
    }
    assert!(!accepted(&changed));
    let mut changed = original.clone();
    if let ir::Ability::PayToIgnore { cost, .. } = &mut changed {
        cost.parts.clear();
    }
    assert!(!accepted(&changed));
    let mut changed = original.clone();
    if let ir::Ability::PayToIgnore { subjects, .. } = &mut changed {
        *subjects = ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source));
    }
    assert!(!accepted(&changed));
    let mut lowering = super::context::Lowering::default();
    lowering.host = Some(super::context::Host::Typed(crate::PermanentType::Creature));
    lowering.zones = Some(vec![crate::AbilityZone::Graveyard]);
    assert!(super::frame::lower_ability(&mut lowering, &original).is_err());
    let conditional = ir::Ability::Conditional {
        condition: ir::Condition::PlayerIsActive(ir::PlayerRef::AbilityController),
        then: vec![original],
        otherwise: vec![],
    };
    assert!(!accepted(&conditional));
}

#[test]
fn pay_ignore_graveyard_owner_is_the_payer() {
    let mut ability = ability();
    if let ir::Ability::PayToIgnore { cost, .. } = &mut ability {
        *cost = serde_json::from_value(serde_json::json!({"parts":[{"Move":{
            "destination":{"Exile":{"arrival":{"counters":[],"states":[]},"visibility":"FaceUp"}},
            "selections":[{"choose":{"Exactly":{"args":3,"kind":"Constant"}},"objects":{"args":{
                "filter":{"kind":"Any"},"kind":"Card","scope":{"Players":{"players":{"args":{
                    "args":{"args":{"kind":"Source"},"kind":"AttachedTo"},"kind":"ControllerOf"},"kind":"One"},"zone":"Graveyard"}}},"kind":"Zone"}}]
        }}]})).unwrap();
    }
    assert!(accepted(&ability));
    if let ir::Ability::PayToIgnore { cost, .. } = &mut ability
        && let [ir::CostPart::Move { selections, .. }] = cost.parts.as_mut_slice()
        && let [
            ir::CostObjectSelection {
                objects:
                    ir::ObjectSet::Zone {
                        scope: ir::ZoneScope::Players { players, .. },
                        ..
                    },
                ..
            },
        ] = selections.as_mut_slice()
    {
        *players = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    }
    assert!(!accepted(&ability));
}
