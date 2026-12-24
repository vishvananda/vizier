use super::*;

fn death_event() -> serde_json::Value {
    serde_json::json!({"ZoneChange":{
        "from":"Battlefield", "to":"Graveyard", "objects":{"kind":"AllOf","args":[
            {"kind":"CardType","args":"Creature"},
            {"kind":"Condition","args":{"kind":"Compare","args":{
                "left":{"kind":"EventHistory","args":{"window":"ThisTurn","measure":"Occurrences",
                    "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any",
                        "recipients":{"Objects":{"kind":"SameObject","args":{"kind":"Candidate"}}},
                        "source_kind":"Permanent","sources":{"kind":"SameObject","args":{"kind":"Source"}},
                        "subject":"Recipient"}}}},
                "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}
            }}}
        ]}
    }})
}

#[test]
fn damage_death_history_operands_refuse_other_events() {
    let event = death_event();
    let parsed: ir::EventSpec = serde_json::from_value(event.clone()).unwrap();
    assert!(super::super::turn_history::source_damage_death(&parsed));
    for (path, replacement) in [
        ("/ZoneChange/from", serde_json::json!("Hand")),
        ("/ZoneChange/objects/args/0/args", serde_json::json!("Land")),
        (
            "/ZoneChange/objects/args/1/args/args/left/args/window",
            serde_json::json!("ThisGame"),
        ),
        (
            "/ZoneChange/objects/args/1/args/args/left/args/event/Damage/sources/args/kind",
            serde_json::json!("Candidate"),
        ),
    ] {
        let mut changed = event.clone();
        *changed.pointer_mut(path).unwrap() = replacement;
        let parsed: ir::EventSpec = serde_json::from_value(changed).unwrap();
        assert!(
            !super::super::turn_history::source_damage_death(&parsed),
            "{path}"
        );
    }
}

#[test]
fn damage_death_return_compiles_with_linked_control_loss() {
    use super::super::{CompilePath, tests::probe_source};
    let source = probe_source(
        "Creature — Vampire",
        "At the beginning of each end step, if a creature dealt damage by this creature this turn died, put that card onto the battlefield under your control. Sacrifice it when you lose control of this creature.",
    );
    let parser = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, compiled) = parser.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{:?}", parser.audit_nodes(&source));
    let card = compiled.unwrap();
    let primary = card
        .abilities
        .iter()
        .find(|ability| {
            vizier_content_magic::damage_history_return::is_return_program(&ability.program)
        })
        .unwrap();
    assert_eq!(
        primary.trigger_captures.as_deref(),
        Some(&[crate::TriggerCapture::DamagedBySourceThisTurnDied][..])
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let primary = catalog
        .abilities
        .iter()
        .find(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.captures == [crate::TriggerCapture::DamagedBySourceThisTurnDied]
            })
        })
        .unwrap();
    let companion =
        vizier_content_magic::damage_history_return::linked_sacrifice(&catalog, primary.id)
            .unwrap();
    let companion = catalog.ability(companion).unwrap();
    assert_eq!(
        catalog
            .program(companion.programs.resolution.unwrap())
            .unwrap(),
        &vizier_content_magic::damage_history_return::sacrifice_program()
    );
}

#[test]
fn damage_death_sacrifice_requires_exact_receipt() {
    let body: ir::Program =
        serde_json::from_value(serde_json::json!({"instructions":[{"kind":"Effect","args":{
            "result":4_294_967_295_u32,"operation":{"kind":"Sacrifice","args":{
                "players":{"kind":"One","args":{"kind":"AbilityController"}},
                "objects":{"kind":"Transition","args":{"phase":"After","result":7}},"choose":null
            }}
        }}]}))
        .unwrap();
    assert_eq!(super::super::body::sacrifice_receipts(&body), Some(vec![7]));
    let mut changed = serde_json::to_value(body).unwrap();
    changed["instructions"][0]["args"]["operation"]["args"]["objects"]["args"]["phase"] =
        serde_json::json!("Before");
    let other: ir::Program = serde_json::from_value(changed).unwrap();
    assert_eq!(super::super::body::sacrifice_receipts(&other), None);
}

#[test]
fn damage_death_move_receipt_requires_matching_delayed_consumer() {
    use super::super::bindings::{Bindings, Resolution, Scope};
    let mut value = serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":7,"operation":{"kind":"Move","args":{
            "objects":{"kind":"FromHistoryDestinations","args":{"event":null,"window":"ThisTurn"}},
            "destination":{"Battlefield":{"arrival":{"controller":null,"counters":[],"states":[],"tapped":false},
                "controller":{"Player":{"kind":"AbilityController"}}}},"qualifiers":[]
        }}}},
        {"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"CreateDelayedTrigger","args":{
            "event":{"Player":{"event":"LosesControl","objects":{"kind":"SameObject","args":{"kind":"Source"}},
                "players":{"kind":"One","args":{"kind":"AbilityController"}}}},
            "expires":null,"intervening_if":null,"start":"Immediately",
            "body":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{
                "kind":"Sacrifice","args":{"choose":null,"objects":{"kind":"Transition","args":{"phase":"After","result":7}},
                    "players":{"kind":"One","args":{"kind":"AbilityController"}}}
            }}}]}
        }}}}
    ]});
    value["instructions"][0]["args"]["operation"]["args"]["objects"]["args"]["event"] =
        death_event();
    let lower = |value: serde_json::Value| {
        let body: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            bindings: Bindings::with_source(),
            ..Scope::default()
        };
        scope.emitter.begin_body();
        super::super::body::lower_program(&mut Lowering::default(), &mut scope, &body)?;
        Ok::<_, super::super::context::Refused>(scope)
    };
    let scope = lower(value.clone()).unwrap();
    assert!(scope.scheduled.is_some());
    assert_eq!(
        scope
            .emitter
            .finish(vizier_rules::ProgramKind::TriggerResolution),
        vizier_content_magic::damage_history_return::return_program()
    );
    for (path, replacement) in [
        (
            "/instructions/1/args/operation/args/body/instructions/0/args/operation/args/objects/args/result",
            serde_json::json!(8),
        ),
        (
            "/instructions/1/args/operation/args/event/Player/objects/args/kind",
            serde_json::json!("EventSubject"),
        ),
        (
            "/instructions/1/args/operation/args/expires",
            serde_json::json!("EndOfTurn"),
        ),
        (
            "/instructions/0/args/operation/args/objects/args/window",
            serde_json::json!("ThisGame"),
        ),
    ] {
        let mut changed = value.clone();
        *changed.pointer_mut(path).unwrap() = replacement;
        assert!(lower(changed).is_err(), "{path}");
    }
}

#[test]
fn scheduled_damage_death_returns_the_graveyard_successor() {
    use super::super::CompilePath;
    let source = r#"{"oracle_id":"a1c50bd1-120d-44ac-af20-13a90fc991e6","name":"Seraph","layout":"normal","mana_cost":"{6}{W}","type_line":"Creature — Angel","oracle_text":"Flying\nWhenever a creature dealt damage by this creature this turn dies, put that card onto the battlefield under your control at the beginning of the next end step. Sacrifice the creature when you lose control of this creature.","power":"4","toughness":"4","keywords":["Flying"]}"#;
    let source: crate::CardSource = serde_json::from_str(source).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let payload =
        card.abilities
            .iter()
            .find(|ability| {
                ability.program
        == vizier_content_magic::zone_change_return::scheduled_battlefield_with_control_loss()
            })
            .unwrap();
    let followup = card
        .abilities
        .iter()
        .find(|ability| {
            ability.link.is_some_and(|link| {
                link.role == vizier_content_magic::DELAYED_FOLLOWUP_LINK_ROLE
                    && link.group == payload.link.unwrap().group
            })
        })
        .unwrap();
    assert_eq!(
        followup.program,
        crate::compiler_schedule::control_loss_sacrifice_program()
    );
    assert!(
        followup
            .spec
            .trigger
            .as_ref()
            .is_some_and(
                |trigger| trigger.event == crate::TriggerEventKind::ControllerChanged
                    && trigger.subject == crate::TriggerSubject::Source
            )
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn scheduled_successor_receipt_rejects_changed_operands() {
    use super::super::bindings::{Bindings, Resolution, Scope};
    let value = serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":7,"operation":{"kind":"Move","args":{
            "objects":{"kind":"One","args":{"kind":"Query","args":{"index":0,"objects":{
                "kind":"InZone","args":{"zone":"Graveyard","objects":{"kind":"One","args":{"kind":"EventDestination"}}}}}}},
            "destination":{"Battlefield":{"arrival":{"controller":null,"counters":[],"states":[],"tapped":false},
                "controller":{"Player":{"kind":"AbilityController"}}}},"qualifiers":[]
        }}}},
        {"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"CreateDelayedTrigger","args":{
            "event":{"Player":{"event":"LosesControl","objects":{"kind":"SameObject","args":{"kind":"Source"}},
                "players":{"kind":"One","args":{"kind":"AbilityController"}}}},
            "expires":null,"intervening_if":null,"start":"Immediately",
            "body":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{
                "kind":"Sacrifice","args":{"choose":null,"objects":{"kind":"One","args":{"kind":"Result","args":{"phase":"After","result":7,"index":0}}},
                    "players":{"kind":"One","args":{"kind":"AbilityController"}}}
            }}}]}
        }}}}
    ]});
    let lower = |value: serde_json::Value| {
        let body: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            bindings: Bindings::with_source(),
            scheduled_successor_payload: true,
            ..Scope::default()
        };
        scope.emitter.begin_body();
        super::super::body::lower_program(&mut Lowering::default(), &mut scope, &body)?;
        Ok::<_, super::super::context::Refused>(scope.scheduled_successor_complete)
    };
    assert!(lower(value.clone()).unwrap());
    for (path, replacement) in [
        (
            "/instructions/0/args/operation/args/objects/args/args/index",
            serde_json::json!(1),
        ),
        (
            "/instructions/0/args/operation/args/objects/args/args/objects/args/zone",
            serde_json::json!("Exile"),
        ),
        (
            "/instructions/1/args/operation/args/body/instructions/0/args/operation/args/objects/args/args/result",
            serde_json::json!(8),
        ),
        (
            "/instructions/1/args/operation/args/event/Player/objects/args/kind",
            serde_json::json!("EventSubject"),
        ),
    ] {
        let mut changed = value.clone();
        *changed.pointer_mut(path).unwrap() = replacement;
        assert!(lower(changed).is_err(), "{path}");
    }
}
