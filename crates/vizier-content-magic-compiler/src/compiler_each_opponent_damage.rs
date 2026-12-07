//! One source deals a fixed amount of damage to every opponent of its controller.

use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    Operation, Program, ProgramKind, ProposalKind, QueryKind, Register, SelectorKind, ValueType,
};

use crate::{AbilityKind, EffectSpec, NumberExpr};

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::OpponentDamage { amount } = effect else {
        return false;
    };
    crate::semantic_tag::hash_extended_tag(
        hash,
        crate::semantic_tag::damage::EFFECT_DEAL_DAMAGE_EACH_OPPONENT,
    );
    crate::hash::hash_number_expr(hash, amount);
    true
}

pub(super) fn lower(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::OpponentDamage {
        amount: NumberExpr::Constant(value),
    } = effect
    else {
        return None;
    };
    let controller = Register::new(0, ValueType::Player);
    let amount = Register::new(1, ValueType::Int);
    let players = Register::new(2, ValueType::PlayerSet);
    let player = Register::new(3, ValueType::Player);
    let is_opponent = Register::new(4, ValueType::Bool);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: if kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
            Capability::StateQuery,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: amount,
                value: *value,
            },
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Simultaneous {
                maximum: MAXIMUM_BOUNDED_ITEMS,
                operations: vec![Operation::ForEach {
                    collection: players,
                    item: player,
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                    authority: IterationAuthority::FiniteCollection,
                    operations: vec![
                        Operation::Query {
                            out: is_opponent,
                            kind: QueryKind::PlayersAreOpponents,
                            inputs: vec![controller, player],
                        },
                        Operation::If {
                            condition: is_opponent,
                            then_operations: vec![Operation::ProposeEvent {
                                kind: ProposalKind::Damage,
                                inputs: vec![player, amount],
                            }],
                            else_operations: Vec::new(),
                        },
                    ],
                }],
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn lowers_opponent_filter_with_simultaneous_damage() {
        let effect = EffectSpec::OpponentDamage {
            amount: NumberExpr::Constant(5),
        };
        let program = lower(&effect, AbilityKind::Spell).unwrap();
        assert_eq!(
            program.parameters,
            vec![Register::new(0, ValueType::Player)]
        );
        assert!(matches!(
            &program.operations[2],
            Operation::Simultaneous { operations, .. }
                if matches!(&operations[0], Operation::ForEach { operations, .. }
                    if matches!(&operations[0], Operation::Query { kind: QueryKind::PlayersAreOpponents, .. }))
        ));
    }

    pub(crate) fn oracle_spell_and_activation_compile() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (index, (name, oracle_text, type_line, mana_cost, power, toughness)) in [
            (
                "Generic Opponent Blast",
                "Generic Opponent Blast deals 3 damage to each opponent.",
                "Instant",
                "{R}",
                None,
                None,
            ),
            (
                "Generic Opponent Automaton",
                "{3}{R}: This creature deals 1 damage to each opponent.",
                "Artifact Creature — Construct",
                "{2}",
                Some("2"),
                Some("1"),
            ),
            (
                "Generic Counter Cost Damager",
                "{T}, Remove an oil counter from this creature: It deals 1 damage to each opponent.",
                "Creature — Goblin",
                "{R}",
                Some("1"),
                Some("1"),
            ),
            (
                "Generic Sacrifice Cost Damager",
                "Sacrifice this creature: It deals 2 damage to each opponent.",
                "Creature — Goblin",
                "{R}",
                Some("1"),
                Some("1"),
            ),
            (
                "Generic Opponent Entry Damager",
                "When this creature enters, it deals 2 damage to each opponent.",
                "Creature — Goblin",
                "{R}",
                Some("2"),
                Some("2"),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let source = serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-{:012}", 2900 + index),
                "name": name, "layout": "normal", "mana_cost": mana_cost,
                "type_line": type_line, "oracle_text": oracle_text,
                "power": power, "toughness": toughness,
            })
            .to_string();
            let card = crate::compile_oracle_fixture(&source, &ruleset)
                .unwrap_or_else(|error| panic!("{name}: {error:?}"));
            let cards = vec![card];
            let linked = crate::ruleset_for_cards(&ruleset, &cards).unwrap();
            let catalog = crate::build_catalog(cards, &linked).unwrap();
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.errors.is_empty(), "{name}: {:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle_text, "{name}");
        }
    }
}
