//! CR 701.39: choose one of your creatures tied for least toughness, without targeting.
use crate::{AbilityKind, AbilitySpec, EffectRecipient, EffectSpec, NumberExpr};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, ProposalKind, Register, ValueType,
};

pub(super) fn resolution_choice() -> crate::ResolutionObjectChoiceSpec {
    crate::ResolutionObjectChoiceSpec {
        predicate: crate::TargetSpecPredicate::SourceControllerPermanentTypes(vec![
            crate::PermanentType::Creature,
        ]),
        source_player: crate::TriggerPlayer::AbilityController,
        chooser: crate::TriggerPlayer::AbilityController,
        minimum: 1,
        maximum: 1,
        reveal: false,
    }
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let (amount, life) = match spec.effects.as_slice() {
        [EffectSpec::Bolster { amount }] => (*amount, None),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                amount: NumberExpr::Constant(life),
                recipient: EffectRecipient::AbilityController,
            }),
            EffectSpec::Bolster { amount },
        ] if *life > 0 => (*amount, Some(*life)),
        _ => return None,
    };
    let controller = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    let mut operations = Vec::new();
    if let Some(life) = life {
        let gained = Register::new(2, ValueType::Int);
        operations.push(Operation::ConstInt {
            out: gained,
            value: life,
        });
        operations.push(Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![controller, gained],
        });
    }
    operations.extend([
        Operation::ConstInt {
            out: count,
            value: i64::from(amount),
        },
        Operation::ApplyAction {
            kind: ActionKind::Bolster,
            inputs: vec![controller, count],
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    let mut capabilities = BTreeSet::from([
        Capability::StateQuery,
        Capability::PlayerDecision,
        Capability::CounterChangeProposal,
        Capability::CoreAction(ActionKind::Bolster),
    ]);
    if life.is_some() {
        capabilities.insert(Capability::LifeChangeProposal);
    }
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: match spec.kind {
            AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
            AbilityKind::Triggered => ProgramKind::TriggerResolution,
            AbilityKind::Static => return None,
        },
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    })
}

pub(super) fn hash(hash: &mut vizier_core::CanonicalHasher, amount: u16) {
    hash.bytes(b"effect.bolster.v1");
    hash.u32(u32::from(amount));
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn oracle_forms_compile_with_shared_action_and_resolution_choice() {
        let rules = crate::default_ruleset().unwrap();
        for (kind, text, life_gain) in [
            ("Sorcery", "Bolster 3.", false),
            ("Instant", "Bolster 4.", false),
            ("Enchantment", "{2}{W}: Bolster 1.", false),
            ("Instant", "You gain 4 life. Bolster 2.", true),
            ("Creature", "When this creature enters, bolster 2.", false),
            ("Creature", "When this creature dies, bolster 1.", false),
        ] {
            let json = serde_json::json!({"oracle_id":"00000000-0000-0000-0000-000000000001", "name":"Generic Foundation", "layout":"normal", "mana_cost":"{2}{W}", "type_line":kind, "oracle_text":text, "keywords":["Bolster"], "power":"2", "toughness":"3"});
            let card = crate::compile_json_line(&json.to_string(), &rules).unwrap();
            if life_gain {
                assert!(crate::catalog_builder::display::is_node_lowered(
                    &card.abilities[0]
                ));
                let program = &card.abilities[0].program;
                assert_eq!(
                    vizier_content_magic::sequence_staging::bolster_after_life_gain(program),
                    Some(2)
                );
            }
            assert_eq!(
                card.coverage.status,
                crate::CoverageStatus::Parsed,
                "{text}"
            );
            assert_eq!(card.abilities.len(), 1, "{text}");
            assert!(
                card.abilities[0]
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(
                        op,
                        Operation::ApplyAction {
                            kind: ActionKind::Bolster,
                            ..
                        }
                    )),
                "{text}"
            );
        }
    }
    pub(crate) fn typed_bolster_artifact_and_rendering_roundtrip() {
        let rules = crate::default_ruleset().unwrap();
        for (kind, text) in [
            ("Instant", "Bolster 4."),
            (
                "Enchantment",
                "{2}{W}: Bolster 1. (Choose a creature with the least toughness among creatures you control and put a +1/+1 counter on it.)",
            ),
            (
                "Sorcery",
                "Bolster 3. (Choose a creature with the least toughness among creatures you control and put three +1/+1 counters on it.)",
            ),
            (
                "Instant",
                "You gain 4 life. Bolster 2. (Choose a creature with the least toughness among creatures you control and put two +1/+1 counters on it.)",
            ),
            ("Creature", "When this creature enters, bolster 2."),
            ("Creature", "When this creature dies, bolster 1."),
        ] {
            let source = serde_json::json!({"oracle_id":"00000000-0000-0000-0000-000000000001", "name":"Generic Foundation", "layout":"normal", "mana_cost":"{2}{W}", "type_line":kind, "oracle_text":text, "keywords":["Bolster"], "power":"2", "toughness":"3"}).to_string();
            let card = crate::compile_json_line(&source, &rules).unwrap();
            assert_eq!(
                card.coverage.status,
                crate::CoverageStatus::Parsed,
                "{text}"
            );
            let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
            let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&artifact).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            let rendered = report.plain_text(&loaded.catalog).unwrap();
            assert_eq!(
                crate::normalize_oracle_for_comparison(&rendered, &card.card.keywords).unwrap(),
                crate::normalize_oracle_for_comparison(text, &card.card.keywords).unwrap()
            );
        }
    }
}
