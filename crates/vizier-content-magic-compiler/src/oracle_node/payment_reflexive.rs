use oracle_ir_grammar::model::visit::{Visitor, Walk};

use super::{
    Lowered, Lowering, NodeAbility, NodeBody, NodeCapability, NodeTriggered, ProgramKind,
    Resolution, Scope, ir, lower_spell, trigger, trigger_frame,
};
use crate::oracle_node::bindings::{EventAmount, EventPlayer};
use crate::oracle_node::event_subject::{self, ObservedPermanent};

/// The created ability of a reflexive trigger. Its announcement and body
/// have a fresh scope: targets are selected only when the trigger is put on
/// the stack, not when its parent is announced. With `inherits` the child can
/// read the object of its creator's event, and with `player` that player.
pub(in crate::oracle_node) fn child(
    lowering: &mut Lowering,
    announcement: &ir::Announcement,
    body: &ir::Program,
    inherits: bool,
    player: bool,
    // "It" of the creating ability is its source, and stays so in the child.
    source: bool,
) -> Lowered<(trigger::NodeTrigger, NodeBody)> {
    let spec = trigger::spec(
        crate::TriggerEventKind::Reflexive,
        crate::TriggerSubject::Any,
    );
    let mut child_trigger = trigger::NodeTrigger::single(spec, true);
    let mut child_frame = trigger_frame(
        lowering.host,
        Some(&mut child_trigger),
        true,
        true,
        announcement,
        body,
    );
    if inherits
        && let super::Frame::Triggered {
            observed_permanent, ..
        } = &mut child_frame
    {
        *observed_permanent = Some(ObservedPermanent::Inherited);
    }
    if source && let super::Frame::Triggered { source_subject, .. } = &mut child_frame {
        *source_subject = true;
    }
    if player && let super::Frame::Triggered { event_player, .. } = &mut child_frame {
        *event_player = EventPlayer::Requested;
    }
    let mut child_body = lower_spell(lowering, child_frame, announcement, body)?;
    child_body.program.kind = ProgramKind::TriggerResolution;
    Ok((child_trigger, child_body))
}

/// "That much" in the created ability is a number that the creating body
/// captures, and the payment stage captures nothing.
fn gives_the_amount(scope: &Scope, body: &ir::Program) -> bool {
    let amount = matches!(
        scope.damage_amount,
        EventAmount::Available | EventAmount::Read(_)
    );
    let mut reads = ReadsAmount(false);
    body.walk(&mut reads);
    amount && reads.0
}

struct ReadsAmount(bool);

impl Visitor for ReadsAmount {
    fn expr(&mut self, expr: &ir::Expr) -> bool {
        self.0 |= matches!(expr, ir::Expr::EventAmount);
        true
    }
}

/// Consume the result of an earlier evidence action in this optional body.
pub(in crate::oracle_node) fn consume_evidence(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::ReflexiveTrigger {
        performed,
        condition,
        announcement,
        body,
    } = operation
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("evidence receipt"),
        ));
    };
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("evidence receipt"),
        )
    };
    let receipt = scope
        .evidence_receipt
        .take()
        .ok_or_else(|| invalid(lowering))?;
    if performed.as_ref().is_none_or(|id| id.0 != receipt)
        || condition.is_some()
        || announcement.modes.is_some()
        || scope.scheduled.is_some()
        || !scope.optional_payment_context
        || !scope.emitter.empty_optional_body()
    {
        return Err(invalid(lowering));
    }
    let mut spec = trigger::spec(
        crate::TriggerEventKind::EvidenceCollected,
        crate::TriggerSubject::Any,
    );
    spec.controller_scope = crate::TriggerControllerScope::SourceController;
    let mut child_trigger = trigger::NodeTrigger::single(spec.clone(), true);
    let child_frame = trigger_frame(
        lowering.host,
        Some(&mut child_trigger),
        true,
        true,
        announcement,
        body,
    );
    let mut child_body = lower_spell(lowering, child_frame, announcement, body)?;
    if child_body.payment.is_some()
        || child_body.scheduled.is_some()
        || child_body.optional_resolution
        || !child_body.program.captures.is_empty()
    {
        return Err(invalid(lowering));
    }
    child_body.program.kind = ProgramKind::TriggerResolution;
    let child_ast = crate::AbilityAst::TriggeredEffects {
        trigger: Box::new(spec),
        active_zones: vec![crate::AbilityZone::Battlefield],
        targets: child_body.targets.clone(),
        effects: Vec::new(),
        duration: None,
        mode_choice: None,
    };
    let Some(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::CollectEvidence { reflexive, .. },
        ..
    }) = scope.payment.as_mut()
    else {
        return Err(invalid(lowering));
    };
    *reflexive = Some(crate::compiler_reflexive::ReflexiveSpec {
        ordinal: 0,
        ability: Box::new(child_ast),
        syntax: "internal.reflexive",
        mechanic: "internal.reflexive",
    });
    scope
        .keyword_actions
        .extend(child_body.keyword_actions.clone());
    scope.scheduled = Some(Box::new(crate::oracle_node::group::part(
        NodeAbility::Triggered(Box::new(NodeTriggered {
            condition: None,
            trigger: child_trigger,
            body: child_body,
            zones: None,
        })),
        crate::oracle_node::group::PartRole::Internal,
    )));
    Ok(())
}

/// "You may pay {cost}. When you do, ..." as one payment stage that queues
/// the trigger itself. It claims only the fixed mana form whose created
/// ability holds no captures. Every other form is an ordinary payment with an
/// ordinary reflexive instruction.
pub(in crate::oracle_node) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let [
        ir::Instruction::Effect {
            operation:
                payment @ ir::Operation::PayCost {
                    player: ir::PlayerRef::AbilityController,
                    cost,
                    optional: false,
                },
            result,
        },
        ir::Instruction::Effect {
            operation:
                reflexive @ ir::Operation::ReflexiveTrigger {
                    performed: Some(performed),
                    condition: None,
                    announcement,
                    body,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice() else {
        return None;
    };
    if scope.resolution != Resolution::Triggered
        || scope.bindings.announces()
        || !scope.emitter.body_is_empty()
        || scope.scheduled.is_some()
        || scope.optional_resolution
        || scope.payment.is_some()
        || result.0 == u32::MAX
        || performed.0 != result.0
        || announcement.modes.is_some()
        || gives_the_amount(scope, body)
    {
        return None;
    }
    let mut stage = || -> Lowered<bool> {
        let cost = crate::oracle_node::flow::payment::fixed_mana(lowering, payment, symbols)?;
        let inherits = event_subject::inheritable(scope);
        let player = scope.event_player != EventPlayer::Unavailable;
        let (child_trigger, child_body) = {
            let source = scope.event_is_source;
            child(lowering, announcement, body, inherits, player, source)?
        };
        if child_body.payment.is_some() || child_body.optional_resolution {
            return Err(lowering.refuse(
                "Operation",
                reflexive,
                NodeCapability::Binding("reflexive payment result"),
            ));
        }
        // The payment stage captures nothing for its trigger, which creates
        // no ability of its own.
        if !child_body.program.captures.is_empty()
            || child_body.scheduled.is_some()
            || child_body.observed_permanent == Some(ObservedPermanent::Inherited)
            || child_body.event_player.is_some()
        {
            return Ok(false);
        }
        let child_ast = crate::AbilityAst::TriggeredEffects {
            trigger: Box::new(child_trigger.spec.clone()),
            active_zones: vec![crate::AbilityZone::Battlefield],
            targets: child_body.targets.clone(),
            effects: Vec::new(),
            duration: None,
            mode_choice: None,
        };
        let keyword_actions = child_body.keyword_actions.clone();
        let child = NodeAbility::Triggered(Box::new(NodeTriggered {
            condition: None,
            trigger: child_trigger,
            body: child_body,
            zones: None,
        }));
        scope.keyword_actions.extend(keyword_actions);
        scope.payment = Some(crate::ResolutionPaymentSpec {
            cost: crate::ResolutionPaymentCostSpec::FixedReflexive {
                cost,
                reflexive: crate::compiler_reflexive::ReflexiveSpec {
                    ordinal: 0,
                    ability: Box::new(child_ast),
                    syntax: "internal.reflexive",
                    mechanic: "internal.reflexive",
                },
            },
            payer: crate::TriggerPlayer::AbilityController,
            effect_on: crate::ResolutionPaymentOutcome::Paid,
            repetition: crate::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        });
        scope.scheduled = Some(Box::new(crate::oracle_node::group::part(
            child,
            crate::oracle_node::group::PartRole::Internal,
        )));
        Ok(true)
    };
    match stage() {
        Ok(true) => Some(Ok(())),
        Ok(false) => None,
        Err(error) => Some(Err(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::CompilePath;

    #[test]
    fn evidence_receipt_normal_compile_links_independent_trigger() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = crate::oracle_node::tests::probe_source(
            "Creature — Human Detective",
            "Whenever this creature attacks, you may collect evidence 3. When you do, put a +1/+1 counter on target creature you control.",
        );
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let parent = catalog.ability(catalog.faces[0].abilities[0]).unwrap();
        let crate::ResolutionPaymentCost::CollectEvidence {
            exile_event_card: false,
            minimum_mana_value,
            reflexive_ordinal: Some(ordinal),
        } = parent.resolution_payment.as_ref().unwrap().cost
        else {
            panic!("evidence payment with reflexive trigger");
        };
        assert_eq!(minimum_mana_value, 3);
        let child = catalog
            .ability(catalog.ability_on_owner(parent.owner, ordinal).unwrap())
            .unwrap();
        assert_eq!(
            child.trigger.as_ref().unwrap().event,
            crate::TriggerEventKind::EvidenceCollected
        );
        assert_eq!(child.targets.len(), 1);
        let program = catalog.program(child.programs.resolution.unwrap()).unwrap();
        assert!(program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::CounterChange,
                ..
            }
        )));
    }

    #[test]
    fn evidence_observer_normal_compile_links_payment_and_token() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = crate::oracle_node::tests::probe_source(
            "Creature — Human Detective",
            "At the beginning of combat on your turn, you may collect evidence 4.\nWhenever you collect evidence, investigate.",
        );
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let parent = catalog.ability(catalog.faces[0].abilities[0]).unwrap();
        assert!(matches!(
            parent.resolution_payment.as_ref().unwrap().cost,
            crate::ResolutionPaymentCost::CollectEvidence {
                exile_event_card: false,
                minimum_mana_value: 4,
                reflexive_ordinal: None
            }
        ));
        let observer = catalog.ability(catalog.faces[0].abilities[1]).unwrap();
        assert_eq!(
            observer.trigger.as_ref().unwrap().event,
            crate::TriggerEventKind::EvidenceCollected
        );
        let program = catalog
            .program(observer.programs.resolution.unwrap())
            .unwrap();
        assert!(program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::CreateToken,
                ..
            }
        )));
        assert!(!catalog.tokens.is_empty());
    }

    #[test]
    fn evidence_reflexive_rejects_unmatched_receipt() {
        let input = serde_json::json!({"instructions":[{"kind":"Optional","args":{
        "decider":{"kind":"AbilityController"}, "body":{"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"Keyword","args":{
                "actor":{"kind":"One","args":{"kind":"AbilityController"}},
                "action":{"CollectEvidence":{"amount":{"kind":"Constant","args":3}}}}}}},
            {"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"ReflexiveTrigger","args":{
                "performed":1,"condition":null,"announcement":{"modes":null,"targets":[]},
                "body":{"instructions":[]}}}}}
        ]}}}]});
        let program: ir::Program = serde_json::from_value(input).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            bindings: crate::oracle_node::bindings::Bindings::with_source(),
            ..Scope::default()
        };
        assert!(
            crate::oracle_node::body::lower_program(&mut Lowering::default(), &mut scope, &program)
                .is_err()
        );
    }

    fn pair() -> serde_json::Value {
        serde_json::json!({"instructions":[{"kind":"Optional","args":{
        "decider":{"kind":"AbilityController"},"body":{"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{
                "player":{"kind":"AbilityController"},"cost":{"parts":[{"Mana":[{"Generic":1}]}]},"optional":false}}}},
            {"kind":"Effect","args":{"result":4_294_967_294u32,"operation":{"kind":"ReflexiveTrigger","args":{
                "performed":0,"condition":null,"announcement":{"modes":null,"targets":[]},
                "body":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_295u32,"operation":{
                    "kind":"Draw","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Constant","args":1}}}}}]}
            }}}}
        ]}}}]})
    }

    fn lower_body(program: &ir::Program) -> Lowered<()> {
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        crate::oracle_node::body::lower_program(&mut Lowering::default(), &mut scope, program)
    }

    #[test]
    fn payment_reflexive_refuses_missing_or_wrong_receipt_and_payer() {
        let mut input = pair();
        for (field, value) in [
            ("performed", serde_json::Value::Null),
            ("performed", serde_json::json!(1)),
        ] {
            input["instructions"][0]["args"]["body"]["instructions"][1]["args"]["operation"]["args"]
                [field] = value;
            let program: ir::Program = serde_json::from_value(input.clone()).unwrap();
            assert!(lower_body(&program).is_err());
        }
        input = pair();
        input["instructions"][0]["args"]["body"]["instructions"][0]["args"]["operation"]["args"]
            ["player"] = serde_json::json!({"kind":"EventSubject"});
        let program: ir::Program = serde_json::from_value(input).unwrap();
        assert!(lower_body(&program).is_err());
        let mut missing = pair();
        missing["instructions"][0]["args"]["body"]["instructions"]
            .as_array_mut()
            .unwrap()
            .remove(0);
        let program: ir::Program = serde_json::from_value(missing).unwrap();

        let mut scope = Scope {
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        assert!(
            crate::oracle_node::body::lower_program(&mut Lowering::default(), &mut scope, &program)
                .is_err()
        );
    }

    #[test]
    fn payment_reflexive_normal_compile_links_catalog_programs() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for (text, proposal) in [
            (
                "Whenever this creature attacks, you may pay {2}{W}. When you do, tap target creature.",
                vizier_rules::ProposalKind::TapState,
            ),
            (
                "When this creature enters, you may pay {2}{R}. When you do, it deals 3 damage to any target.",
                vizier_rules::ProposalKind::Damage,
            ),
        ] {
            let source = crate::oracle_node::tests::probe_source("Creature — Dragon", text);
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(
                path,
                CompilePath::Node,
                "{:?}",
                compiler.audit_nodes(&source)
            );
            let card = result.unwrap();
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
            let parent = catalog.ability(catalog.faces[0].abilities[0]).unwrap();
            let payment = parent.resolution_payment.as_ref().unwrap();
            assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
            assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
            let crate::ResolutionPaymentCost::FixedReflexive {
                reflexive_ordinal, ..
            } = payment.cost
            else {
                panic!("fixed reflexive payment");
            };
            assert_eq!(reflexive_ordinal, u32::MAX);
            let child_id = catalog
                .ability_on_owner(parent.owner, reflexive_ordinal)
                .unwrap();
            assert!(!catalog.faces[0].abilities.contains(&child_id));
            let child = catalog.ability(child_id).unwrap();
            assert_eq!(child.targets.len(), 1);
            let trigger = child.trigger.as_ref().unwrap();
            assert_eq!(trigger.event, crate::TriggerEventKind::Reflexive);
            assert_eq!(trigger.subject, crate::TriggerSubject::Any);
            let parent_program = catalog
                .program(parent.programs.resolution.unwrap())
                .unwrap();
            assert!(parent_program.parameters.is_empty());
            assert_eq!(
                parent_program.operations,
                vec![vizier_rules::Operation::Return]
            );
            let child_program = catalog.program(child.programs.resolution.unwrap()).unwrap();
            assert!(
                child_program.operations.iter().any(|op| matches!(op,
                vizier_rules::Operation::ProposeEvent { kind, .. } if *kind == proposal)),
                "{child_program:?}"
            );
        }
    }

    #[test]
    fn payment_reflexive_normal_compile_links_role_token() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for text in [
            "When this creature enters, you may pay {1}. When you do, create a Young Hero Role token attached to target creature you control.",
            "At the beginning of combat on your turn, you may pay {1}. When you do, create a Sorcerer Role token attached to target creature you control.",
        ] {
            let source = crate::oracle_node::tests::probe_source("Creature — Human", text);
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(
                path,
                CompilePath::Node,
                "{:?}",
                compiler.audit_nodes(&source)
            );
            let card = result.unwrap();
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
            let parent = catalog.ability(catalog.faces[0].abilities[0]).unwrap();
            let crate::ResolutionPaymentCost::FixedReflexive {
                reflexive_ordinal, ..
            } = parent.resolution_payment.as_ref().unwrap().cost
            else {
                panic!("payment")
            };
            let child = catalog
                .ability(
                    catalog
                        .ability_on_owner(parent.owner, reflexive_ordinal)
                        .unwrap(),
                )
                .unwrap();
            let program = catalog.program(child.programs.resolution.unwrap()).unwrap();
            assert!(
                program.operations.iter().any(|op| matches!(
                    op,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::TokenCreationAttached,
                        ..
                    }
                )),
                "{program:?}"
            );
            assert_eq!(child.targets.len(), 1);
            assert!(!catalog.tokens.is_empty());
        }
    }
}
