//! Each player chooses both sacrifices before the simultaneous move (101.4).
use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::simultaneous_sacrifice::{
    SacrificeDomain, SacrificePair, SacrificeScope,
};
use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS};

pub(crate) fn pair_domains(
    operation: &ir::Operation,
    player_matches: impl Fn(&ir::PlayerRef) -> bool,
) -> Option<[SacrificeDomain; 2]> {
    let ir::Operation::Together(operations) = operation else {
        return None;
    };
    let [first, second] = operations.as_slice() else {
        return None;
    };
    Some([
        domain(first, &player_matches)?,
        domain(second, &player_matches)?,
    ])
}

fn domain(
    operation: &ir::Operation,
    player_matches: &impl Fn(&ir::PlayerRef) -> bool,
) -> Option<SacrificeDomain> {
    use ir::ObjectFilter::{AllOf, CardType as Type, Not};
    let ir::Operation::Sacrifice {
        players: ir::PlayerSet::One(player),
        objects:
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter,
            },
        choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
    } = operation
    else {
        return None;
    };
    if !player_matches(player) {
        return None;
    }
    if matches!(filter, Type(CardType::Artifact)) {
        return Some(SacrificeDomain::Artifact);
    }
    if matches!(filter, Type(CardType::Land)) {
        return Some(SacrificeDomain::Land);
    }
    let AllOf(filters) = filter else {
        return None;
    };
    match filters.as_slice() {
        [Type(CardType::Creature), Type(CardType::Artifact)]
        | [Type(CardType::Artifact), Type(CardType::Creature)] => {
            Some(SacrificeDomain::ArtifactCreature)
        }
        [Type(CardType::Creature), Not(filter)] | [Not(filter), Type(CardType::Creature)]
            if matches!(filter.as_ref(), Type(CardType::Artifact)) =>
        {
            Some(SacrificeDomain::NonartifactCreature)
        }
        _ => None,
    }
}

/// A target is bound by the announcement. An opponent loop binds a
/// different chooser on each visit, with one joint commitment at the end.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    operations: &[ir::Operation],
    visited: Option<(&ir::PlayerSet, u32)>,
) -> Lowered<()> {
    // The pair action visits the opponents of the controller.
    let opponent = visited
        .filter(|(domain, _)| {
            matches!(
                domain,
                ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
            )
        })
        .map(|(_, binding)| binding);
    let domains = pair_domains(operation, |player| match opponent {
        Some(binding) => matches!(player,ir::PlayerRef::Bound(id) if id.0==binding),
        None => matches!(
            player,
            ir::PlayerRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }
        ),
    });
    let chooser = if opponent.is_some() {
        SacrificeScope::Opponents
    } else {
        SacrificeScope::Player
    };
    if let Some(domains) = domains
        && visited.is_some() == opponent.is_some()
        && scope.resolution == Resolution::Spell
        && scope.emitter.body_is_empty()
        && (SacrificePair {
            scope: chooser,
            domains,
            count: 1,
        })
        .role_count()
            == Some(2)
        && (opponent.is_some() && !scope.bindings.announces() && scope.extent == Extent::Whole
            || opponent.is_none() && scope.bindings.single_player_target())
    {
        let player = if opponent.is_some() {
            scope.controller()
        } else {
            scope
                .bindings
                .sole_target(0)
                .expect("checked one player")
                .register
        };
        let mode = scope.emitter.constant(chooser.tag());
        let first = scope.emitter.constant(domains[0].tag());
        let second = scope.emitter.constant(domains[1].tag());
        super::operation::apply(
            scope,
            ActionKind::SimultaneousSacrifice,
            vec![player, mode, first, second],
            MAXIMUM_BOUNDED_ITEMS,
        );
        return Ok(());
    }
    if let Some(result) =
        super::sacrifice_described::lower(lowering, scope, operation, operations, visited)
    {
        return result;
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Engine("simultaneous sacrifice of these described permanents"),
    ))
}

/// The engine rechecks this sole announced target before asking for both
/// sacrifices. A damage continuation uses the same player register. Stage
/// only the validated conversion of that player, never a new recipient.
pub(super) fn stage_damage(
    program: &mut vizier_rules::Program,
    targets: &[crate::TargetSpec],
) -> bool {
    use vizier_content_magic::simultaneous_sacrifice as pair;
    use vizier_rules::{Operation as Op, ProposalKind};
    let [
        Op::ValidateTarget {
            target,
            target_spec: 1,
        },
        prefix @ ..,
        Op::AsTarget {
            out: recipient,
            input,
        },
        Op::ConstInt {
            out: amount,
            value: damage,
        },
        Op::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs,
        },
        Op::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    if targets != [crate::ability_spec::one(crate::TargetSpecPredicate::Player)]
        || program.parameters.as_slice() != [*target]
        || input != target
        || *damage <= 0
        || inputs.as_slice() != [*recipient, *amount]
        || !program.captures.is_empty()
    {
        return false;
    }
    let [
        _,
        Op::ConstInt { value: first, .. },
        Op::ConstInt { value: second, .. },
        _,
    ] = prefix
    else {
        return false;
    };
    let (Some(first), Some(second)) = (
        SacrificeDomain::from_tag(*first),
        SacrificeDomain::from_tag(*second),
    ) else {
        return false;
    };
    let pair = SacrificePair {
        scope: SacrificeScope::Player,
        domains: [first, second],
        count: 1,
    };
    let before = pair::program(pair, None);
    if pair.role_count() != Some(2) || prefix != &before.operations[..before.operations.len() - 1] {
        return false;
    }
    *program = pair::program(pair, Some(*damage));
    true
}
