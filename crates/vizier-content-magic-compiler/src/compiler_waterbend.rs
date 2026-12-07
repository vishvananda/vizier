//! Waterbend is a cost procedure, not an intrinsic keyword ability.

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    use vizier_rules::{
        ActionKind, Capability, Operation, Program, ProgramKind, ProposalKind, Register, ValueType,
    };
    let (draw, cost, count) = match spec.effects.as_slice() {
        [crate::EffectSpec::DiscardUnlessWaterbend { cost, count }] => (None, *cost, *count),
        [
            crate::EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count: crate::NumberExpr::Constant(draw),
                recipient: crate::EffectRecipient::AbilityController,
            }),
            crate::EffectSpec::DiscardUnlessWaterbend { cost, count },
        ] => (Some(*draw), *cost, *count),
        _ => return None,
    };
    let payer = Register::new(0, ValueType::Player);
    let amount = Register::new(1, ValueType::Int);
    let discard = Register::new(2, ValueType::Int);
    let mut operations = Vec::new();
    let mut capabilities = std::collections::BTreeSet::from([
        Capability::PlayerDecision,
        Capability::CoreAction(ActionKind::WaterbendOrDiscard),
    ]);
    if let Some(draw) = draw {
        let draw_register = Register::new(3, ValueType::Int);
        operations.extend([
            Operation::ConstInt {
                out: draw_register,
                value: draw,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![payer, draw_register],
            },
        ]);
        capabilities.insert(Capability::DrawProposal);
    }
    operations.extend([
        Operation::ConstInt {
            out: amount,
            value: i64::from(cost),
        },
        Operation::ConstInt {
            out: discard,
            value: i64::from(count),
        },
        Operation::ApplyAction {
            kind: ActionKind::WaterbendOrDiscard,
            inputs: vec![payer, amount, discard],
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if spec.kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![payer],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn assert_foundation() {
        activated_costs_lower_and_render_without_intrinsic_waterbend();
        resolution_payment_follows_draw_and_renders_its_exact_cost();
        waterbend_metadata_does_not_admit_a_near_miss();
    }

    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
        ruleset_for_cards,
    };

    fn assert_artifact_round_trip(source: &serde_json::Value, compiled: &crate::CompiledCard) {
        let evidence = crate::draft_evidence(std::slice::from_ref(compiled)).unwrap();
        let artifact = crate::compile_cardpack_artifact(&source.to_string(), &evidence).unwrap();
        let loaded = crate::load_cardpack(&artifact).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
    }

    pub(crate) fn activated_costs_lower_and_render_without_intrinsic_waterbend() {
        let ruleset = default_ruleset().unwrap();
        for effect in [
            "Draw a card, then discard a card.",
            "This creature can't be blocked this turn.",
            "This creature has base power and toughness 5/2 until end of turn.",
        ] {
            let text = format!("Waterbend {{3}}: {effect}");
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b671", "name":"Generic Waterbend Subject", "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"5", "oracle_text":text, "keywords":["Waterbend"]});
            let compiled = compile_json_line(&source.to_string(), &ruleset).unwrap();
            assert!(compiled.card.keywords.is_empty());
            assert_artifact_round_trip(&source, &compiled);
            let ruleset = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
            let catalog = build_catalog(vec![compiled], &ruleset).unwrap();
            assert_eq!(
                catalog.abilities[0]
                    .activation
                    .as_ref()
                    .unwrap()
                    .dynamic_mana_cost,
                Some(crate::ActivationManaCost::Waterbend)
            );
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
        }
    }

    pub(crate) fn resolution_payment_follows_draw_and_renders_its_exact_cost() {
        let ruleset = default_ruleset().unwrap();
        let text = "Draw three cards. Then discard a card unless you waterbend {2}.";
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b673", "name":"Generic Resolution Cost", "layout":"normal", "type_line":"Sorcery", "mana_cost":"{3}{U}", "oracle_text":text, "keywords":["Waterbend"]});
        let compiled = compile_json_line(&source.to_string(), &ruleset).unwrap();
        assert_artifact_round_trip(&source, &compiled);
        let mut different = compiled.clone();
        let Some(crate::EffectSpec::DiscardUnlessWaterbend { cost, .. }) =
            different.abilities[0].spec.effects.last_mut()
        else {
            panic!("typed conditional payment");
        };
        *cost += 1;
        assert_ne!(
            compiled.abilities[0].evidence_hash(),
            different.abilities[0].evidence_hash(),
            "the evidence hash must distinguish printed payment amounts"
        );
        let ruleset = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = build_catalog(vec![compiled], &ruleset).unwrap();
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
        let program = catalog
            .program(catalog.abilities[0].programs.resolution.unwrap())
            .unwrap();
        assert!(matches!(
            program.operations[1],
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Draw,
                ..
            }
        ));
        assert!(matches!(
            program.operations[4],
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::WaterbendOrDiscard,
                ..
            }
        ));
    }

    pub(crate) fn waterbend_metadata_does_not_admit_a_near_miss() {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b672", "name":"Generic Near Miss", "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"5", "oracle_text":"Waterbend-like {3}: Draw a card.", "keywords":["Waterbend"]});
        assert!(compile_json_line(&source.to_string(), &default_ruleset().unwrap()).is_err());
    }
}
