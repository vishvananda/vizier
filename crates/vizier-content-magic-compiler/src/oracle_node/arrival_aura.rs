//! A move and the indefinite characteristics given to its sole arrival
//! (rules 611.2e and 303.4f). Use the same entry action as a move that
//! states the changes in its destination.

use super::super::{Change, Lowered, Lowering, NodeCapability, Scope, lower_changes, multiple};
use crate::oracle_node::{frame, group, objects, static_ability};
use oracle_ir_grammar::model::ir;

pub(in crate::oracle_node) fn aura_arrival(program: &ir::Program) -> Option<ir::Program> {
    let [
        first @ ir::Instruction::Effect {
            operation:
                ir::Operation::Move {
                    objects: moved,
                    qualifiers,
                    ..
                },
            result,
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::CreateContinuousEffect {
                    source: ir::ObjectRef::Source,
                    affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(after)),
                    changes,
                    duration: ir::Duration::Indefinite,
                    evaluation: ir::EffectEvaluation::Snapshot,
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    if !objects::graveyard_event_destination(moved)
        || !qualifiers.is_empty()
        || result.0 == u32::MAX
        || !objects::after_singleton(after, result.0)
    {
        return None;
    }
    grants(changes)?;
    let mut movement = first.clone();
    let ir::Instruction::Effect {
        operation:
            ir::Operation::Move {
                destination: ir::MovementDestination::Battlefield { arrival, .. },
                ..
            },
        ..
    } = &mut movement
    else {
        return None;
    };
    if !arrival.states.is_empty() || !arrival.counters.is_empty() || arrival.controller.is_some() {
        return None;
    }
    arrival
        .states
        .push(ir::BattlefieldState::Changes(changes.clone()));
    Some(ir::Program {
        instructions: vec![movement],
    })
}

/// Any loss precedes enchant and the other granted ability. The latter
/// may be activated on the Aura or grant abilities to its host.
pub(super) fn grants(changes: &[ir::Change]) -> Option<(&ir::Ability, &ir::Ability)> {
    let [
        prefix @ ..,
        ir::Change::GrantAbility(enchant),
        ir::Change::GrantAbility(rule),
    ] = changes
    else {
        return None;
    };
    let types = if let [types @ .., ir::Change::RemoveAllAbilities] = prefix {
        types
    } else {
        prefix
    };
    if !matches!(types, [ir::Change::SetCardTypes(types), ir::Change::Subtypes(edit)]
        if matches!(types.as_slice(), [oracle_ir_grammar::model::mtg_types::CardType::Enchantment])
            && super::gives_aura(edit))
        || !matches!(
            enchant.as_ref(),
            ir::Ability::Enchant {
                hosts: ir::EnchantHosts::Permanents(_)
            }
        )
    {
        return None;
    }
    if let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        announcement,
        ..
    } = rule.as_ref()
        && announcement.targets.is_empty()
        && announcement.modes.is_none()
    {
        return Some((enchant, rule));
    }
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::AttachedTo(host))),
        changes: given,
    } = rule.as_ref()
    else {
        return None;
    };
    (matches!(host.as_ref(), ir::ObjectRef::Source)
        && !given.is_empty()
        && given.iter().all(|change| matches!(change,
            ir::Change::GrantAbility(ability) if matches!(ability.as_ref(), ir::Ability::Activated { .. })
        ))).then_some((enchant, rule))
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    changes: &[ir::Change],
) -> Lowered<Vec<Change>> {
    let (enchant, rule) = grants(changes).expect("checked entry grant");
    let (change, prefix) = changes.split_last().expect("has an ability grant");
    let mut result = lower_changes(lowering, scope, prefix, None, false)?;
    // The companion's selector is that of the new enchant ability.
    let host = static_ability::enchant_host(std::slice::from_ref(enchant));
    if matches!(rule, ir::Ability::Activated { .. }) {
        // The Aura activates this ability. Resolve its AttachedTo(Source)
        // against the current attachment, without adding an announced target.
        let previous = std::mem::replace(&mut lowering.host, host);
        let activation = multiple::activated_grant(lowering, scope, change, rule);
        lowering.host = previous;
        result.push(activation?);
        return Ok(result);
    }
    let node = lowering.on_recipient(|lowering| {
        lowering.host = host;
        lowering.field("GrantAbility", |lowering| {
            frame::lower_ability(lowering, rule)
        })
    });
    let gap = |lowering: &mut Lowering| {
        lowering.refuse(
            "Change",
            change,
            NodeCapability::Engine("nested attachment grant"),
        )
    };
    let frame::NodeAbility::Static(mut node) = node? else {
        return Err(gap(lowering));
    };
    let Some(mut grant) = node.grant.take() else {
        return Err(gap(lowering));
    };
    // Each grant receives one independent definition, just as on a printed
    // Aura. Keep its activated companion off the Aura's own ability list.
    let mut abilities = std::mem::take(&mut grant.preceding);
    abilities.push(grant.granted.clone());
    for granted in abilities {
        multiple::check_grant_room(lowering, scope, change)?;
        grant.granted = granted;
        node.grant = Some(grant.clone());
        result.push(multiple::add_grant(
            scope,
            group::part(
                frame::NodeAbility::Static(node.clone()),
                group::PartRole::ContinuousGrantCompanion,
            ),
        ));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use crate::oracle_node::CompilePath;

    #[test]
    fn arrival_activation_belongs_to_aura_and_reads_live_host() {
        use vizier_rules::{Operation, QueryKind};

        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "name": "Bronzehide Lion", "layout": "normal",
            "oracle_id": "0db3b29e-e21c-4240-8e5e-959ba6bcf706",
            "type_line": "Creature — Cat", "mana_cost": "{G}{W}",
            "power": "3", "toughness": "3", "colors": ["G", "W"],
            "oracle_text": "{G}{W}: This creature gains indestructible until end of turn.\nWhen this creature dies, return it to the battlefield. It's an Aura enchantment with enchant creature you control and \"{G}{W}: Enchanted creature gains indestructible until end of turn,\" and it loses all other abilities."
        })).unwrap();
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, compiled) = grammar.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node);
        let card = compiled.unwrap();
        let activated: Vec<_> = card
            .abilities
            .iter()
            .filter(|ability| ability.spec.activation.is_some())
            .collect();
        assert_eq!(activated.len(), 2);
        let original = activated.iter().find(|a| a.intrinsic).unwrap();
        let granted = activated.iter().find(|a| !a.intrinsic).unwrap();
        assert_eq!(original.spec.activation, granted.spec.activation);
        assert_ne!(original.ordinal, granted.ordinal);
        assert!(granted.spec.targets.is_empty());
        assert_eq!(granted.continuous_programs.len(), 1);
        assert!(granted.program.operations.iter().any(|op| {
            matches!(
                op,
                Operation::Query {
                    kind: QueryKind::AttachedObject,
                    ..
                }
            )
        }));
        let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &rules).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
    }

    #[test]
    fn returning_aura_separates_activated_companions_from_face() {
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "11e3f1d3-9d78-4c00-b965-e14407fd5210",
            "name": "Old-Growth Troll",
            "layout": "normal", "type_line": "Creature — Troll Warrior",
            "mana_cost": "{G}{G}{G}", "power": "4", "toughness": "4",
            "oracle_text": "Trample\nWhen Old-Growth Troll dies, if it was a creature, return it to the battlefield. It's an Aura enchantment with enchant Forest you control and \"Enchanted Forest has '{T}: Add {G}{G}' and '{1}, {T}, Sacrifice this land: Create a tapped 4/4 green Troll Warrior creature token with trample.'\"",
            "keywords": ["Trample"], "produced_mana": ["G"], "colors": ["G"]
        })).unwrap();
        let (path, card) = grammar.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node);
        let card = card.unwrap();
        let linked: Vec<_> = card.abilities.iter().filter(|a| !a.intrinsic).collect();
        assert_eq!(linked.len(), 5);
        let ordinals: std::collections::BTreeSet<_> = linked.iter().map(|a| a.ordinal).collect();
        assert_eq!(ordinals.len(), linked.len());
        let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &rules).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
    }

    #[test]
    fn player_counter_mana_preserves_single_choice_and_rejects_other_recipients() {
        use crate::oracle_node::mana::source_counter_followup;
        use oracle_ir_grammar::model::ir;
        let mut body = serde_json::json!({"instructions": [
            {"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"AddMana","args":{
                "players":{"kind":"One","args":{"kind":"AbilityController"}},
                "mana":{"Repeat":{"amount":{"kind":"Constant","args":3},"choice":"Once",
                    "production":{"ChooseOne":[
                        {"Amount":{"color":"White","amount":{"kind":"Constant","args":1}}},
                        {"Amount":{"color":"Green","amount":{"kind":"Constant","args":1}}}
                    ]}}},"restriction":null
            }}}},
            {"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"PutCounters","args":{
                "placements":[{"kind":{"Named":"RadCounter"},"amount":{"kind":"Constant","args":2},
                    "recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"AbilityController"}}},
                    "selection":null}]
            }}}}
        ]});
        let read = |value: &serde_json::Value| {
            let program: ir::Program = serde_json::from_value(value.clone()).unwrap();
            source_counter_followup(&program)
        };
        let lowered = read(&body).unwrap();
        assert_eq!(lowered.mana_kinds.len(), 2);
        assert_eq!(lowered.program.parameters.len(), 2);
        body["instructions"][1]["args"]["operation"]["args"]["placements"][0]["recipients"] =
            serde_json::json!({"kind":"Players","args":{"kind":"All"}});
        assert!(read(&body).is_none());
    }
}
