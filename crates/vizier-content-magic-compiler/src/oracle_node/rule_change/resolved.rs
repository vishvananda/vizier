//! The static rule that a resolving spell or ability states for players. The
//! reader of static rules states it; a resolving effect has no printed zones.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::Program;

use super::{offered_cost, player_static, prohibition};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};

pub(in crate::oracle_node) fn resolved(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
    this_turn: bool,
) -> Lowered<Program> {
    if let ir::PlayerRule::TapOthersForMana {
        permanents: ir::ObjectFilter::CardType(super::CardType::Land),
        modifier,
    } = rule
        && this_turn
        && matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
        && matches!(modifier.as_ref(), ir::Operand::Term { family, form, operands }
            if family == "ManaUseModifier" && form == "CanOnlySpendOnSpells"
                && matches!(operands.as_slice(), [ir::Operand::Filter(ir::ObjectFilter::Any)]))
    {
        let mut emitter = super::Emitter::default();
        let kind = emitter.constant(i64::from(super::PermanentType::Land.runtime_bit()));
        let payments = emitter.constant(i64::from(vizier_content_magic::ManaPayments::CAST));
        emitter.push(vizier_rules::Operation::EmitRestriction {
            kind: vizier_rules::RestrictionKind::TapOthersForMana,
            inputs: vec![kind, payments],
        });
        return Ok(emitter.finish(vizier_rules::ProgramKind::ContinuousContribution));
    }
    // The count of one player's casts has its own reader.
    if let ir::PlayerRule::LimitPerTurn { .. } = rule
        && let Some(program) = crate::oracle_node::player_rule::spell_limit(
            players,
            &[ir::Change::PlayerRule(rule.clone())],
        )
    {
        return Ok(program);
    }
    if matches!(rule, ir::PlayerRule::DevotionBonus(_)) {
        return Err(lowering.refuse(
            "PlayerRule",
            rule,
            NodeCapability::Engine("temporary devotion increase"),
        ));
    }
    // Offers are read from the abilities of permanents only.
    if let ir::PlayerRule::SpellCost { modifier, .. } = rule
        && offered_cost::states_offer(modifier)
    {
        return Err(lowering.refuse(
            "PlayerRule",
            rule,
            NodeCapability::Engine("offered cost for a time"),
        ));
    }
    // So are the permissions to spend mana.
    if matches!(rule, ir::PlayerRule::SpendManaAs { .. }) {
        return Err(lowering.refuse(
            "PlayerRule",
            rule,
            NodeCapability::Engine("mana spending rule for a time"),
        ));
    }
    if let ir::PlayerRule::Visibility {
        objects,
        audience: ir::VisibilityAudience::AffectedPlayer,
    } = rule
        && matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
    {
        return crate::oracle_node::library_access::timed_look(lowering, objects);
    }
    let zones = lowering.zones.take();
    if matches!(rule, ir::PlayerRule::PlayPermission { .. }) {
        let program =
            crate::oracle_node::library_access::timed_permission(lowering, rule, this_turn);
        lowering.zones = zones;
        return program;
    }
    // A prohibition of one act reads its filter here. Some static forms of
    // the same rule are rules of a permanent, which a resolution cannot keep.
    let act = if let ir::PlayerRule::Prohibit(action) = rule {
        prohibition::player_act(lowering, players, rule, action)
    } else {
        Ok(None)
    };
    let program = act.and_then(|act| match act {
        Some(program) => Ok(program),
        None => player_static(lowering, players, rule),
    });
    lowering.zones = zones;
    program
}

#[cfg(test)]
mod tests {
    use super::{Lowering, ir, resolved};
    use oracle_ir_grammar::model::mtg_types::CardType;
    use vizier_content_magic::{
        ManaPayments, PermanentType, StaticRestriction, decode_static_restriction,
    };

    #[test]
    fn tap_others_requires_a_timed_rule_and_a_supported_spending_condition() {
        let rule = |kind, filter| ir::PlayerRule::TapOthersForMana {
            permanents: ir::ObjectFilter::CardType(kind),
            modifier: Box::new(ir::Operand::Term {
                family: "ManaUseModifier".into(),
                form: "CanOnlySpendOnSpells".into(),
                operands: vec![ir::Operand::Filter(filter)],
            }),
        };
        let you = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
        let lands = rule(CardType::Land, ir::ObjectFilter::Any);
        let lower = |players, rule, turn| resolved(&mut Lowering::default(), players, rule, turn);
        let program = lower(&you, &lands, true).unwrap();
        assert_eq!(
            decode_static_restriction(&program).unwrap(),
            StaticRestriction::TapOthersForMana {
                permanent: PermanentType::Land,
                payments: ManaPayments::CAST,
            }
        );
        assert!(lower(&you, &lands, false).is_err());
        assert!(lower(&ir::PlayerSet::All, &lands, true).is_err());
        let artifacts = rule(CardType::Artifact, ir::ObjectFilter::Any);
        assert!(lower(&you, &artifacts, true).is_err());
        let creatures = rule(
            CardType::Land,
            ir::ObjectFilter::CardType(CardType::Creature),
        );
        assert!(lower(&you, &creatures, true).is_err());
        for index in [0, 1] {
            let mut malformed = program.clone();
            let vizier_rules::Operation::ConstInt { value, .. } = &mut malformed.operations[index]
            else {
                panic!("expected a constant operand");
            };
            *value = 255;
            assert!(decode_static_restriction(&malformed).is_err());
        }
    }
}
