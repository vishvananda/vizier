//! Oracle clash compositions share a typed action and a captured outcome.

use crate::{AbilityKind, AbilitySpec, EffectRecipient, EffectSpec, NumberExpr};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CLASH_WIN_CAPTURE, Capability, CaptureKind, CaptureSpec, Operation, Program,
    ProgramKind, ProposalKind, Register, ValueType,
};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let (last, prefix) = spec.effects.split_last()?;
    let EffectSpec::Clash {
        success,
        repeat_process,
    } = last
    else {
        return None;
    };
    if !matches!(spec.kind, AbilityKind::Spell | AbilityKind::Triggered) {
        return None;
    }
    let mut branch = spec.clone();
    branch.effects.clone_from(success);
    let program = if success.is_empty() {
        Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: if spec.kind == AbilityKind::Triggered {
                ProgramKind::TriggerResolution
            } else {
                ProgramKind::Resolution
            },
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: BTreeSet::new(),
            operations: vec![Operation::Return],
        }
    } else {
        crate::compiler::lower_spec(&branch)
    };
    let mut steps = Vec::new();
    for effect in prefix {
        let (proposal, amount, capability) = match effect {
            EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count: NumberExpr::Constant(count),
                recipient: EffectRecipient::AbilityController,
            }) => (ProposalKind::Draw, *count, Capability::DrawProposal),
            EffectSpec::LoseLife {
                amount: NumberExpr::Constant(amount),
                recipient: EffectRecipient::AbilityController,
            } => (
                ProposalKind::LifeChange,
                -*amount,
                Capability::LifeChangeProposal,
            ),
            _ => return None,
        };
        steps.push((proposal, amount, capability));
    }
    with_win(program, steps, *repeat_process)
}

pub(crate) fn with_win(
    mut program: Program,
    steps: Vec<(ProposalKind, i64, Capability)>,
    repeat_process: bool,
) -> Option<Program> {
    let ruleset = crate::default_ruleset().ok()?;
    let mut next = u16::try_from(ruleset.verify(&program).ok()?.register_count).ok()?;
    let mut allocate = |kind| {
        let out = Register::new(next, kind);
        next += 1;
        out
    };
    let controller = if let Some(player) = program
        .parameters
        .iter()
        .find(|p| p.value_type == ValueType::Player)
    {
        *player
    } else {
        let player = allocate(ValueType::Player);
        program.parameters.push(player);
        player
    };
    let mut operations = Vec::new();
    for (proposal, amount, capability) in steps {
        let value = allocate(ValueType::Int);
        operations.extend([
            Operation::ConstInt {
                out: value,
                value: amount,
            },
            Operation::ProposeEvent {
                kind: proposal,
                inputs: vec![controller, value],
            },
        ]);
        program.required_capabilities.insert(capability);
    }
    let repeat = allocate(ValueType::Bool);
    let won = allocate(ValueType::Bool);
    operations.extend([
        Operation::ConstBool {
            out: repeat,
            value: repeat_process,
        },
        Operation::ApplyAction {
            kind: ActionKind::Clash,
            inputs: vec![controller, repeat],
            continuation_slot: Some(0),
            item_bound: 2,
        },
        Operation::LoadCapture {
            out: won,
            capture_tag: CLASH_WIN_CAPTURE,
        },
    ]);
    program.operations.pop();
    operations.extend([
        Operation::If {
            condition: won,
            then_operations: std::mem::take(&mut program.operations),
            else_operations: Vec::new(),
        },
        Operation::Return,
    ]);
    program.operations = operations;
    program.captures.push(CaptureSpec {
        tag: CLASH_WIN_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Bool,
    });
    program
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::Clash));
    program
        .required_capabilities
        .extend(ActionKind::Clash.contract().required_capabilities);
    Some(program)
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Clash {
        success,
        repeat_process,
    } = effect
    else {
        return false;
    };
    crate::semantic_tag::hash_extended_tag(hash, crate::semantic_tag::procedures::EFFECT_CLASH);
    hash.bool(*repeat_process);
    hash.u64(success.len() as u64);
    for effect in success {
        crate::hash::hash_effect_spec(hash, effect);
    }
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn oracle_clash_compositions_round_trip_through_cardpack_and_rules_text() {
        let rules = crate::default_ruleset().unwrap();
        for (index, text) in [
            "Draw a card. Clash with an opponent. If you win, return Trial to its owner's hand.",
            "You lose 2 life and draw two cards, then clash with an opponent. If you win, repeat this process.",
            "When this creature enters, clash with an opponent. If you win, put a +1/+1 counter on this creature.",
            "When this creature enters, clash with an opponent. If you win, put two +1/+1 counters on this creature.",
        ].into_iter().enumerate() {
            let creature = text.starts_with("When ");
            let source = serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-{:012}", 73000 + index),
                "name": "Trial", "layout": "normal", "type_line": if creature { "Creature — Warrior" } else { "Sorcery" },
                "oracle_text": text, "keywords": ["Clash"],
                "power": if creature { Some("2") } else { None },
                "toughness": if creature { Some("3") } else { None },
            }).to_string();
            let compiled = crate::compile_json_line(&source, &rules).unwrap_or_else(|error| panic!("{text}: {error:?}"));
            let program = &compiled.abilities[0].program;
            assert_eq!(
                vizier_rules::inspect_invocations(program)
                    .actions
                    .iter()
                    .filter(|action| action.kind == ActionKind::Clash)
                    .count(),
                1
            );
            assert!(program.captures.iter().any(|capture| capture.tag == CLASH_WIN_CAPTURE));
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let encoded = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&encoded).unwrap();
            let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            let rendered = report.plain_text(&loaded.catalog).unwrap();
            assert_eq!(rendered, text, "clash renders its complete Oracle composition");
        }
    }
}
