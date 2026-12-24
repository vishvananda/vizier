//! "You may spend mana as though it were mana of any color" (rule 609.4b):
//! a permission of the ability's controller, or of every player, for every
//! payment, for the costs of described spells or for the activation costs of
//! described sources.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Operation, Program, ProgramKind, ProhibitedAct, ProhibitedPlayers, RestrictionKind, SpendScope,
};

use super::prohibition;
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability, Refused};

/// The payments that no permission describes.
const PAYMENTS: &str = "mana spending rule for some payments only";

fn gap(lowering: &mut Lowering, rule: &ir::PlayerRule, name: &'static str) -> Refused {
    lowering.refuse("PlayerRule", rule, NodeCapability::Engine(name))
}

pub(super) fn lower(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
) -> Lowered<Program> {
    let ir::PlayerRule::SpendManaAs { spend_as, on } = rule else {
        return Err(gap(
            lowering,
            rule,
            "no payment reads this mana spending rule",
        ));
    };
    let everyone = if let ir::PlayerSet::All = players {
        true
    } else if let ir::PlayerSet::One(ir::PlayerRef::AbilityController) = players {
        false
    } else {
        return Err(gap(lowering, rule, "mana spending rule of this player set"));
    };
    let types = match spend_as {
        ir::SpendAs::AnyColor => false,
        ir::SpendAs::AnyType => true,
        ir::SpendAs::ColorlessAsAnyColor
        | ir::SpendAs::SnowAsAnyColor
        | ir::SpendAs::ColorAsAnyColor(_) => {
            return Err(gap(lowering, rule, "spending rule for one kind of mana"));
        }
    };
    // The permission is read from the permanents (rule 611.3).
    if !matches!(
        lowering.zones.as_deref(),
        None | Some([crate::AbilityZone::Battlefield])
    ) {
        return Err(gap(
            lowering,
            rule,
            "mana spending rule of an ability outside the battlefield",
        ));
    }
    let (abilities, described) = match on {
        ir::ManaPayment::Anything => {
            return Ok(crate::compiler_effects::constant_restriction_program(
                vec![i64::from(everyone), i64::from(types)],
                RestrictionKind::ManaSpendAsAny,
            ));
        }
        ir::ManaPayment::Spells(spells) => (false, spells),
        // "The activation costs of this artifact's abilities": the sources
        // of the abilities are described.
        ir::ManaPayment::Abilities(sources) => {
            if let ir::ObjectFilter::AbilityOf(sources) = sources {
                (true, &**sources)
            } else {
                (true, sources)
            }
        }
    };
    let players = if everyone {
        ProhibitedPlayers::EachPlayer
    } else {
        ProhibitedPlayers::Controller
    };
    let mut scope = Scope::default();
    let (predicate, inputs) = lowering.field("on", |lowering| {
        prohibition::described(lowering, &mut scope, described, |lowering| {
            gap(lowering, rule, PAYMENTS)
        })
    })?;
    if abilities
        && predicate.as_ref().is_some_and(|predicate| {
            !vizier_content_magic::activation_source_predicate_is_supported(predicate)
        })
    {
        return Err(gap(lowering, rule, PAYMENTS));
    }
    scope.emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::SpendAsAny(SpendScope { abilities, types }, players),
        predicate,
        inputs,
    });
    Ok(scope.emitter.finish(ProgramKind::ContinuousContribution))
}
