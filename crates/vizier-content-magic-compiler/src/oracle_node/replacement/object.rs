//! Object-event restrictions supported by the battlefield catalog slot.
use super::{Lowered, Lowering, NodeAbility, NodeCapability, modification};
use oracle_ir::counter::CounterKind;
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

pub(super) fn lower(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    if let ir::ReplacementEvent::Object {
        event: replaced,
        objects,
    } = event
        && let Some(action) = replaced_action(*replaced)
    {
        return super::action::lower(lowering, action, event, objects, body);
    }
    if let Some(counter) = untap_counter_guard(event) {
        return untap_replacement(lowering, event, body, counter);
    }
    if lowering.battlefield_only() && leaves_battlefield_exile(event, body) {
        let program = super::super::mechanic_cast::restriction(
            vizier_rules::RestrictionKind::SourceLeavesBattlefieldExile,
            &[],
        );
        return Ok(NodeAbility::Static(super::super::NodeStatic {
            contribution: None,
            effects: Vec::new(),
            zones: None,
            program,
            grant: None,
            additional_costs: Vec::new(),
            event_body: None,
        }));
    }
    if lowering.battlefield_only() && regenerates_source(event, body) {
        let program = super::super::mechanic_cast::restriction(
            vizier_rules::RestrictionKind::RegeneratesWhenDestroyed,
            &[],
        );
        return Ok(NodeAbility::Static(super::super::NodeStatic {
            contribution: None,
            effects: Vec::new(),
            zones: None,
            program,
            grant: None,
            additional_costs: Vec::new(),
            event_body: None,
        }));
    }
    if lowering.battlefield_only() && sheds_counters(event, body) {
        let program = super::super::mechanic_cast::restriction(
            vizier_rules::RestrictionKind::CountersReplaceDestruction,
            &[],
        );
        return Ok(NodeAbility::Static(super::super::NodeStatic {
            contribution: None,
            effects: Vec::new(),
            zones: None,
            program,
            grant: None,
            additional_costs: Vec::new(),
            event_body: None,
        }));
    }
    if !lowering.battlefield_only() || lowering.host_type() != Some(crate::PermanentType::Land) {
        return Err(lowering.refuse("ReplacementEvent", event, super::gaps::event(event)));
    }
    lowering.field("event", |lowering| event_subject(lowering, event))?;
    lowering.field("body", |lowering| replacement_body(lowering, body))?;
    let program = super::super::mechanic_cast::restriction(
        vizier_rules::RestrictionKind::AuraSacrificeForIndestructible,
        &[],
    );
    if !matches!(
        crate::decode_static_restriction(&program),
        Ok(vizier_content_magic::StaticRestriction::AuraSacrificeForIndestructible)
    ) {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no stored land restriction with these operands"),
        ));
    }
    Ok(NodeAbility::Static(super::super::NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

/// The keyword action that a body can replace.
fn replaced_action(event: ir::ReplacedObjectEvent) -> Option<vizier_content_magic::ReplacedAction> {
    match event {
        ir::ReplacedObjectEvent::Explores => Some(vizier_content_magic::ReplacedAction::Explore),
        ir::ReplacedObjectEvent::Connives => Some(vizier_content_magic::ReplacedAction::Connive),
        ir::ReplacedObjectEvent::Destroyed
        | ir::ReplacedObjectEvent::LeavesBattlefield
        | ir::ReplacedObjectEvent::UntapsInUntapStep
        | ir::ReplacedObjectEvent::Adapts
        | ir::ReplacedObjectEvent::BecomesTapped
        | ir::ReplacedObjectEvent::AssignsCombatDamage => None,
    }
}

/// "If another creature you control with a +1/+1 counter on it would be
/// destroyed, instead remove all +1/+1 counters from it and all damage
/// already dealt to it is healed" (rule 614.1a).
fn sheds_counters(event: &ir::ReplacementEvent, body: &ir::Program) -> bool {
    let ir::ReplacementEvent::Object {
        event: ir::ReplacedObjectEvent::Destroyed,
        objects: ir::ObjectFilter::AllOf(parts),
    } = event
    else {
        return false;
    };
    if !matches!(
        parts.as_slice(),
        [
            ir::ObjectFilter::CardType(CardType::Creature),
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            ir::ObjectFilter::Not(other),
            ir::ObjectFilter::Counters {
                kind: Some(CounterKind::PowerToughness(1, 1)),
                comparison: ir::Comparison::GreaterOrEqual,
                value,
            },
        ] if matches!(other.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
            && matches!(value, ir::Expr::Constant(1))
    ) {
        return false;
    }
    let [cancel, remove, heal] = body.instructions.as_slice() else {
        return false;
    };
    matches!(modification(cancel), Some(ir::EventChange::Cancel))
        && matches!(
            remove,
            ir::Instruction::Effect {
                operation: ir::Operation::RemoveCounters { removals },
                ..
            } if matches!(
                removals.as_slice(),
                [ir::CounterRemoval {
                    amount: ir::CounterAmount::All,
                    kind: Some(CounterKind::PowerToughness(1, 1)),
                    recipients: ir::Recipients::Objects(ir::ObjectSet::One(
                        ir::ObjectRef::EventSubject
                    )),
                    ..
                }]
            )
        )
        && matches!(
            heal,
            ir::Instruction::Effect {
                operation: ir::Operation::RemoveMarkedDamage {
                    objects: ir::ObjectSet::One(ir::ObjectRef::EventSubject),
                },
                ..
            }
        )
}

/// "If this creature would be destroyed, regenerate it" (rules 614.1a and
/// 701.19c). "It" is the permanent that would be destroyed.
fn regenerates_source(event: &ir::ReplacementEvent, body: &ir::Program) -> bool {
    matches!(
        event,
        ir::ReplacementEvent::Object {
            event: ir::ReplacedObjectEvent::Destroyed,
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        }
    ) && matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::CreateRegenerationShields {
                objects: ir::ObjectSet::One(ir::ObjectRef::EventSubject | ir::ObjectRef::Source),
            },
            ..
        }]
    )
}

/// "If this permanent would leave the battlefield, exile it instead of putting
/// it anywhere else." The self-reference names the object that has the ability
/// even when the printed sentence uses one of its card types (rule 700.7).
fn leaves_battlefield_exile(event: &ir::ReplacementEvent, body: &ir::Program) -> bool {
    let ir::ReplacementEvent::Object {
        event: ir::ReplacedObjectEvent::LeavesBattlefield,
        objects,
    } = event
    else {
        return false;
    };
    let same_source = |part: &ir::ObjectFilter| {
        matches!(part, ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
    };
    let is_source = if let ir::ObjectFilter::AllOf(parts) = objects {
        parts.iter().any(same_source)
            && parts
                .iter()
                .all(|part| same_source(part) || matches!(part, ir::ObjectFilter::CardType(_)))
    } else {
        same_source(objects)
    };
    is_source && super::super::body::departure_exile_fact(body)
}

/// The runtime only evaluates this restriction during the affected
/// permanent's controller's untap step and only while the counter is present.
fn untap_counter_guard(event: &ir::ReplacementEvent) -> Option<crate::CounterKind> {
    let ir::ReplacementEvent::Object {
        event: ir::ReplacedObjectEvent::UntapsInUntapStep,
        objects:
            ir::ObjectFilter::Counters {
                kind: Some(kind),
                comparison: ir::Comparison::Greater,
                value: ir::Expr::Constant(0),
            },
    } = event
    else {
        return None;
    };
    super::super::vocabulary::resolved_counter(kind)
}

fn untap_replacement(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    body: &ir::Program,
    counter: crate::CounterKind,
) -> Lowered<NodeAbility> {
    use super::super::bindings::UntapReplacementFact as Fact;
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no untap replacement but counter removal from the source"),
        )
    };
    // The catalog's deployed renderer supports this restriction only for
    // wind counters; other kinds remain refused until it supports them.
    if !lowering.battlefield_only() || counter != crate::CounterKind::Wind {
        return Err(invalid(lowering));
    }
    if super::super::body::untap_replacement_facts(body).as_deref()
        != Some([Fact::Cancel, Fact::RemoveEventCounters(counter)].as_slice())
    {
        return Err(invalid(lowering));
    }
    let program = super::super::mechanic_cast::restriction(
        vizier_rules::RestrictionKind::ReplaceUntapWithCounterRemoval,
        &[counter.runtime_tag()],
    );
    Ok(NodeAbility::Static(super::super::NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

fn event_subject(lowering: &mut Lowering, event: &ir::ReplacementEvent) -> Lowered<()> {
    if matches!(event, ir::ReplacementEvent::Object {
        event: ir::ReplacedObjectEvent::Destroyed,
        objects: ir::ObjectFilter::SameObject(ir::ObjectRef::AttachedTo(source)),
    } if matches!(source.as_ref(), ir::ObjectRef::Source))
    {
        Ok(())
    } else {
        Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no destruction replacement of this attached object"),
        ))
    }
}

fn replacement_body(lowering: &mut Lowering, body: &ir::Program) -> Lowered<()> {
    let [cancel, sacrifice, grant] = body.instructions.as_slice() else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no destruction replacement with these steps"),
        ));
    };
    if !matches!(modification(cancel), Some(ir::EventChange::Cancel)) {
        return Err(lowering.refuse(
            "Instruction",
            cancel,
            NodeCapability::Engine("no destruction replacement that does not cancel first"),
        ));
    }
    if !matches!(
        sacrifice,
        ir::Instruction::Effect {
            operation: ir::Operation::Sacrifice {
                choose: None,
                objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
            ..
        }
    ) {
        return Err(lowering.refuse(
            "Instruction",
            sacrifice,
            NodeCapability::Engine("no destruction replacement that sacrifices another object"),
        ));
    }
    if !matches!(grant, ir::Instruction::Effect { operation: ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::EventSubject)),
        changes, duration: ir::Duration::EndOfTurn, evaluation: ir::EffectEvaluation::Snapshot,
    }, .. } if matches!(changes.as_slice(), [ir::Change::GrantKeyword(ir::Keyword::Indestructible)]))
    {
        return Err(lowering.refuse(
            "Instruction",
            grant,
            NodeCapability::Engine("no destruction replacement that protects another object"),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::{CompilePath, context::Host, tests::probe_source};
    use vizier_content_magic::StaticRestriction;

    fn untap_counter_replacement() -> serde_json::Value {
        serde_json::json!({"kind":"Replacement","args":{
            "active":"Battlefield",
            "event":{"Object":{"event":"UntapsInUntapStep","objects":{"kind":"Counters","args":{"kind":{"Named":"WindCounter"},"comparison":"Greater","value":{"kind":"Constant","args":0}}}}},
            "body":{"instructions":[
                {"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":"Cancel"}},"result":4_294_967_295u32}},
                {"kind":"Effect","args":{"operation":{"kind":"RemoveCounters","args":{"removals":[{"player":{"kind":"AbilityController"},"recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"EventSubject"}}},"kind":{"Named":"WindCounter"},"amount":"All","selection":null}]}},"result":4_294_967_294u32}}
            ]}
        }})
    }

    #[test]
    fn untap_replacement_requires_matching_ordered_counter_operands() {
        let value = untap_counter_replacement();
        let ability: ir::Ability = serde_json::from_value(value.clone()).unwrap();
        let result = super::super::lower_replacement(&mut Lowering::default(), &ability).unwrap();
        let NodeAbility::Static(node) = result else {
            panic!("static replacement")
        };
        assert_eq!(
            crate::decode_static_restriction(&node.program).unwrap(),
            StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: crate::UntapRestrictionSubject::PermanentsWithCounter {
                    counter: crate::CounterKind::Wind
                },
            }
        );
        for pointer in [
            "/args/event/Object/objects/args/value/args",
            "/args/body/instructions/1/args/operation/args/removals/0/kind/Named",
            "/args/body/instructions/1/args/operation/args/removals/0/recipients/args/args/kind",
        ] {
            let mut changed = value.clone();
            *changed.pointer_mut(pointer).unwrap() = if pointer.ends_with("value/args") {
                1.into()
            } else if pointer.ends_with("kind/Named") {
                "OreCounter".into()
            } else {
                "Source".into()
            };
            let ability: ir::Ability = serde_json::from_value(changed).unwrap();
            assert!(super::super::lower_replacement(&mut Lowering::default(), &ability).is_err());
        }
        let mut reversed = value;
        reversed["args"]["body"]["instructions"]
            .as_array_mut()
            .unwrap()
            .swap(0, 1);
        let ability: ir::Ability = serde_json::from_value(reversed).unwrap();
        assert!(super::super::lower_replacement(&mut Lowering::default(), &ability).is_err());
    }

    #[test]
    fn freyalises_winds_normal_program_and_catalog() {
        use vizier_rules::{Operation, ProposalKind};
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"ffeb792a-6df0-46c1-badc-4deb857f7d48",
            "name":"Freyalise's Winds","layout":"normal","mana_cost":"{2}{G}{G}",
            "type_line":"Enchantment","keywords":[],
            "oracle_text":"Whenever a permanent becomes tapped, put a wind counter on it.\nIf a permanent with a wind counter on it would untap during its controller's untap step, remove all wind counters from it instead."
        })).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let triggered = card
            .abilities
            .iter()
            .find(|a| {
                a.spec.trigger.as_ref().is_some_and(|t| {
                    t.event == crate::TriggerEventKind::PermanentTapped
                        && t.subject == crate::TriggerSubject::Any
                })
            })
            .unwrap();
        let operations = &triggered.program.operations;
        let holds = |register, expected| {
            operations.iter().any(|op| {
                matches!(op,
                Operation::ConstInt { out, value } if *out == register && *value == expected)
            })
        };
        assert!(operations.iter().any(|op| matches!(op,
            Operation::ProposeEvent { kind: ProposalKind::CounterChange, inputs }
                if inputs.len() == 3
                    && holds(inputs[1], crate::CounterKind::Wind.runtime_tag())
                    && holds(inputs[2], 1))));
        assert!(
            card.abilities
                .iter()
                .any(|a| crate::decode_static_restriction(&a.program).ok()
                    == Some(StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                        subject: crate::UntapRestrictionSubject::PermanentsWithCounter {
                            counter: crate::CounterKind::Wind
                        }
                    }))
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    fn replacement() -> serde_json::Value {
        serde_json::json!({"kind":"Replacement","args":{
            "active":"Battlefield",
            "event":{"Object":{"event":"Destroyed","objects":{"kind":"SameObject","args":{"kind":"AttachedTo","args":{"kind":"Source"}}}}},
            "body":{"instructions":[
                {"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":"Cancel"}},"result":4_294_967_295u32}},
                {"kind":"Effect","args":{"operation":{"kind":"Sacrifice","args":{"choose":null,"objects":{"kind":"One","args":{"kind":"Source"}},"players":{"kind":"One","args":{"kind":"AbilityController"}}}},"result":4_294_967_294u32}},
                {"kind":"Effect","args":{"operation":{"kind":"CreateContinuousEffect","args":{"source":{"kind":"Source"},"affected":{"Objects":{"kind":"One","args":{"kind":"EventSubject"}}},"changes":[{"kind":"GrantKeyword","args":{"kind":"Indestructible"}}],"duration":"EndOfTurn","evaluation":"Snapshot"}},"result":4_294_967_293u32}}
            ]}
        }})
    }

    #[test]
    fn attached_land_destruction_operands_refuse_changes() {
        for edit in 0..10 {
            let mut value = replacement();
            let args = &mut value["args"];
            match edit {
                0 => args["active"] = "Everywhere".into(),
                1 => args["event"]["Object"]["event"] = "LeavesBattlefield".into(),
                2 => {
                    args["event"]["Object"]["objects"]["args"]["args"]["kind"] =
                        "EventSubject".into();
                }
                3 => {
                    args["body"]["instructions"][0]["args"]["operation"]["args"]["change"] =
                        serde_json::json!({"SetTapped": true});
                }
                4 => {
                    args["body"]["instructions"][1]["args"]["operation"]["args"]["players"]["args"]
                        ["kind"] = "ActivePlayer".into();
                }
                5 => {
                    args["body"]["instructions"][1]["args"]["operation"]["args"]["objects"]["args"]
                        ["kind"] = "EventSubject".into();
                }
                6 => {
                    args["body"]["instructions"][2]["args"]["operation"]["args"]["duration"] =
                        "EndOfCombat".into();
                }
                7 => {
                    args["body"]["instructions"][2]["args"]["operation"]["args"]["affected"]["Objects"]
                        ["args"]["kind"] = "Source".into();
                }
                8 => {
                    args["body"]["instructions"][2]["args"]["operation"]["args"]["changes"][0]["args"]
                        ["kind"] = "Flying".into();
                }
                9 => {
                    args["body"]["instructions"][2]["args"]["operation"]["args"]["source"]["kind"] =
                        "EventSubject".into();
                }
                _ => unreachable!(),
            }
            // Some variants have no corresponding grammar value; the decoder
            // itself must refuse those before lowering.
            if let Ok(ability) = serde_json::from_value::<ir::Ability>(value) {
                let mut lowering = Lowering::default();
                lowering.host = Some(Host::Typed(crate::PermanentType::Land));
                assert!(
                    super::super::lower_replacement(&mut lowering, &ability).is_err(),
                    "edit {edit}"
                );
            }
        }
        let ability: ir::Ability = serde_json::from_value(replacement()).unwrap();
        assert!(super::super::lower_replacement(&mut Lowering::default(), &ability).is_err());
        let mut lowering = Lowering::default();
        lowering.host = Some(Host::Typed(crate::PermanentType::Land));
        assert!(super::super::lower_replacement(&mut lowering, &ability).is_ok());
    }

    #[test]
    fn attached_land_destruction_normal_program_and_catalog() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for animation in [
            "Enchanted land is a 3/3 red Spirit creature with haste. It's still a land.",
            "Enchanted land is a 4/5 green Spirit creature with vigilance and haste. It's still a land.",
        ] {
            let text = format!(
                "Enchant land you control\n{animation}\nIf enchanted land would be destroyed, instead sacrifice this Aura and that land gains indestructible until end of turn."
            );
            let mut source = probe_source("Enchantment — Aura", &text);
            source.keywords = vec!["Enchant".into()];
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
            let card = result.unwrap();
            let animation_program = card
                .abilities
                .iter()
                .find(|ability| {
                    ability.static_selector.as_ref().is_some_and(|selector| {
                        selector.object_relation == crate::StaticObjectRelation::AttachedToSource
                    })
                })
                .unwrap();
            let changes =
                vizier_content_magic::decode_static_operations(&animation_program.program).unwrap();
            assert!(changes.iter().any(|change| matches!(
                change,
                vizier_content_magic::StaticOperation::SetConstantBasePowerToughness { .. }
            )));
            let ability = card
                .abilities
                .iter()
                .find(|ability| {
                    crate::decode_static_restriction(&ability.program).ok()
                        == Some(StaticRestriction::AuraSacrificeForIndestructible)
                })
                .unwrap();
            assert!(ability.display.is_some());
            assert!(
                ability
                    .keywords
                    .contains(&crate::GrantedKeyword::Indestructible)
            );
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        }
    }
}
