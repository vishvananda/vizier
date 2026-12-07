//! Ninjutsu is an activated ability of a hand card, with an announcement cost.
use crate::{
    AbilityAst, AbilityKind, AbilitySpec, AbilityZone, AdditionalCostSpec, EffectSpec,
    ZoneMoveDestination,
};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(crate) fn ninjutsu(cost: crate::ManaCostExpr) -> (AbilityAst, &'static str, &'static str) {
    let mut activation = crate::ability_spec::ordinary_activation(cost, false);
    activation.source_disposition = crate::ActivationSourceDisposition::None;
    activation.active_zones = Some(vec![AbilityZone::Hand]);
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: vec![AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::RevealSourceReturnUnblockedAttacker,
            )],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(
                crate::SourceMovement {
                    object: vizier_content_text::effect::SourceMovementObject::Source,
                    optional: false,
                    followup: None,
                    destination: ZoneMoveDestination::SourceControllerBattlefield,
                },
            ))],
            duration: None,
        },
        "keyword.ninjutsu_mana",
        "combat.ninjutsu",
    )
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Activated
        || spec.active_zones != [AbilityZone::Hand]
        || spec.additional_costs
            != [AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::RevealSourceReturnUnblockedAttacker,
            )]
        || spec.effects
            != [EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(
                crate::SourceMovement {
                    object: vizier_content_text::effect::SourceMovementObject::Source,
                    optional: false,
                    followup: None,
                    destination: ZoneMoveDestination::SourceControllerBattlefield,
                },
            ))]
        || !spec.targets.is_empty()
    {
        return None;
    }
    let source = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let defender = Register::new(2, ValueType::Target);
    let defending_player = Register::new(3, ValueType::Player);
    let battlefield = Register::new(4, ValueType::Region);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, controller, defender, defending_player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::PutTappedAttacking),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: battlefield,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::ApplyAction {
                kind: ActionKind::PutTappedAttacking,
                inputs: vec![source, battlefield, controller, defender, defending_player],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn assert_ninjutsu_regressions() {
        oracle_compiles_renders_and_round_trips();
        keyword_order_preserves_printed_clause_ordinals();
    }

    use super::*;
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
        ruleset_for_cards,
    };

    pub(crate) fn oracle_compiles_renders_and_round_trips() {
        let base = default_ruleset().unwrap();
        for cost in ["{0}", "{3}{B}", "{1}{U}{B}"] {
            let reminder = format!(
                "Ninjutsu {cost} ({cost}, Return an unblocked attacker you control to hand: Put this card onto the battlefield from your hand tapped and attacking.)"
            );
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a049", "name":"Generic Ninjutsu Subject", "layout":"normal", "type_line":"Creature — Ninja", "mana_cost":"{3}", "oracle_text":reminder, "power":"3", "toughness":"2", "keywords":["Ninjutsu"]}).to_string();
            let compiled = compile_json_line(&source, &base).unwrap();
            let spec = &compiled.abilities[0].spec;
            assert_eq!(spec.active_zones, [AbilityZone::Hand]);
            assert_eq!(
                spec.additional_costs,
                [AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::RevealSourceReturnUnblockedAttacker
                )]
            );
            let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let catalog = build_catalog(vec![compiled], &ruleset).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            assert_eq!(loaded.catalog.canonical_hash(), catalog.canonical_hash());
            for (policy, expected) in [
                (ReminderPolicy::None, format!("Ninjutsu {cost}")),
                (ReminderPolicy::Standard, reminder),
            ] {
                let rendered =
                    RulesTextRenderer::new(&catalog, policy).render_card(catalog.cards[0].id);
                assert!(rendered.is_complete(), "{:?}", rendered.errors);
                assert_eq!(rendered.plain_text(&catalog).unwrap(), expected);
            }
        }
    }
    fn keyword_order_preserves_printed_clause_ordinals() {
        let base = default_ruleset().unwrap();
        for text in [
            "Ninjutsu {1}{B}\nLifelink",
            "Double strike\nNinjutsu {3}{W}",
            "Ninjutsu {1}{U}\nFlying\nWhen this creature enters, draw a card.",
            "Flying\nNinjutsu {1}{U}\nWhen this creature enters, draw a card.",
        ] {
            let keywords = if text.contains("Lifelink") {
                vec!["Ninjutsu", "Lifelink"]
            } else if text.contains("Double strike") {
                vec!["Double strike", "Ninjutsu"]
            } else {
                vec!["Flying", "Ninjutsu"]
            };
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a049", "name":"Generic Ninjutsu Subject", "layout":"normal", "type_line":"Creature — Ninja", "mana_cost":"{3}", "oracle_text":text, "power":"3", "toughness":"2", "keywords":keywords}).to_string();
            let compiled = compile_json_line(&source, &base).unwrap();
            let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
            let catalog = build_catalog(vec![compiled], &ruleset).unwrap();
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
        }
    }
}
