//! Owner of the player rules that lift one limit on the activation of
//! abilities (rules 302.6, 602.5d and 606.3). Each is one `EmitProhibition`
//! with the act [`ProhibitedAct::LiftActivationLimit`]: it names the act, the
//! players and the sources exactly as a prohibition of an activation does.
//!
//! The engine lifts a limit only for the controller of the source.
//!
//! Work: one visit of each atom of the two filters.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActivationAllowance, ObjectPredicate, Operation, Program, ProgramKind, ProhibitedAct,
    ProhibitedPlayers, Register,
};

use crate::oracle_node::bindings::{Scope, SourceBinding};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability, Refused};
use crate::oracle_node::{chosen_filter, filter};

/// The abilities that the rule names, by what tells them apart.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Any,
    Loyalty,
    Equip,
    PowerUp,
}

pub(super) fn lower(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
    abilities: &ir::ObjectFilter,
    grant: &ir::ActivationGrant,
) -> Lowered<Program> {
    // "Abilities of permanents you control" names every player and binds the
    // one who controls the source of the ability.
    let own_sources = matches!(players, ir::PlayerSet::All)
        && named(abilities).is_some_and(|(_, sources)| {
            sources.map(all_of).unwrap_or_default().iter().any(|atom| {
                matches!(
                    atom,
                    ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                        ir::PlayerRef::AbilityController
                    ))
                )
            })
        });
    if !matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) && !own_sources
    {
        return Err(gap(
            lowering,
            rule,
            "activation limit lifted for another player",
        ));
    }
    // The engine reads the rules of permanents and of resolved effects.
    if !matches!(
        lowering.zones.as_deref(),
        None | Some([crate::AbilityZone::Battlefield])
    ) {
        return Err(gap(
            lowering,
            rule,
            "rule that an object outside the battlefield states",
        ));
    }
    let Some((class, sources)) = named(abilities) else {
        return Err(gap(lowering, rule, "activation limit of these abilities"));
    };
    let allowance = match allowance(class, grant) {
        Ok(allowance) => allowance,
        Err(name) => return Err(gap(lowering, rule, name)),
    };
    let atoms = source_atoms(sources);
    // Haste is a property of creatures that the activator controls.
    if allowance == ActivationAllowance::AsThoughHaste && atoms.is_empty() {
        return Err(gap(lowering, rule, "activation limit of these abilities"));
    }
    let mut scope = Scope::default();
    let (predicate, inputs) = if atoms.is_empty() {
        (None, Vec::new())
    } else {
        described(lowering, &mut scope, rule, atoms)?
    };
    scope.emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::LiftActivationLimit(allowance, ProhibitedPlayers::Controller),
        predicate,
        inputs,
    });
    Ok(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

fn gap(lowering: &mut Lowering, rule: &ir::PlayerRule, name: &'static str) -> Refused {
    lowering.refuse("PlayerRule", rule, NodeCapability::Engine(name))
}

fn all_of(filter: &ir::ObjectFilter) -> &[ir::ObjectFilter] {
    if let ir::ObjectFilter::AllOf(members) = filter {
        members
    } else {
        std::slice::from_ref(filter)
    }
}

/// The class and the source filter of the abilities. `None` is a filter with
/// an atom that this reader does not have.
fn named(abilities: &ir::ObjectFilter) -> Option<(Class, Option<&ir::ObjectFilter>)> {
    let mut class = Class::Any;
    let mut sources = None;
    for atom in all_of(abilities) {
        let named = if matches!(atom, ir::ObjectFilter::OnStack(ir::StackTrait::Loyalty)) {
            Class::Loyalty
        } else if matches!(
            atom,
            ir::ObjectFilter::OnStack(ir::StackTrait::Keyword(ir::AbilityKeyword::Equip))
        ) {
            Class::Equip
        } else if matches!(
            atom,
            ir::ObjectFilter::OnStack(ir::StackTrait::Keyword(ir::AbilityKeyword::PowerUp))
        ) {
            Class::PowerUp
        } else if let ir::ObjectFilter::AbilityOf(objects) = atom
            && sources.is_none()
        {
            sources = Some(objects.as_ref());
            continue;
        } else {
            return None;
        };
        if class != Class::Any {
            return None;
        }
        class = named;
    }
    Some((class, sources))
}

/// The one allowance that the grant states for this class. The error names
/// what the engine lacks for another grant.
fn allowance(
    class: Class,
    grant: &ir::ActivationGrant,
) -> Result<ActivationAllowance, &'static str> {
    use ir::ActivationGrant as G;
    let any_time = || match class {
        Class::Loyalty => Ok(ActivationAllowance::InstantLoyalty),
        Class::Equip => Ok(ActivationAllowance::InstantEquip),
        Class::Any => Err("instant speed for every activated ability"),
        Class::PowerUp => Err("activation limit of these abilities"),
    };
    match grant {
        G::AsThoughHaste => match class {
            Class::Any => Ok(ActivationAllowance::AsThoughHaste),
            Class::Loyalty | Class::Equip | Class::PowerUp => {
                Err("activation limit of these abilities")
            }
        },
        G::InstantSpeed | G::InstantSpeedDuring(ir::PlayerSet::All) => any_time(),
        G::InstantSpeedDuring(_) => Err("instant speed activation on some turns"),
        G::AtLeastEachTurn(ir::Expr::Constant(2)) if class == Class::Loyalty => {
            Ok(ActivationAllowance::TwiceLoyalty)
        }
        G::AtLeastEachTurn(_) | G::AdditionalTimes(_) => {
            Err("additional activation count of a turn")
        }
        G::AdditionalLifetimeUses(ir::Expr::Constant(1)) if class == Class::PowerUp => {
            Ok(ActivationAllowance::PowerUpAgain)
        }
        G::AdditionalLifetimeUses(_) => Err("additional lifetime activation"),
        G::AsThoughNotActivated => Err("activation of a spent once-only ability"),
        G::OtherController { .. } => Err("activation by another player"),
    }
}

/// The atoms about the sources that the engine does not already hold: a
/// source is a permanent that the activator controls.
fn source_atoms(sources: Option<&ir::ObjectFilter>) -> Vec<ir::ObjectFilter> {
    let mut atoms = Vec::new();
    for atom in sources.map(all_of).unwrap_or_default() {
        if !matches!(
            atom,
            ir::ObjectFilter::Any
                | ir::ObjectFilter::InZone(ir::ZoneScope::Shared(ir::EventZone::Battlefield))
                | ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                    ir::PlayerRef::AbilityController
                ))
        ) {
            atoms.push(atom.clone());
        }
    }
    atoms
}

fn described(
    lowering: &mut Lowering,
    scope: &mut Scope,
    rule: &ir::PlayerRule,
    mut atoms: Vec<ir::ObjectFilter>,
) -> Lowered<(Option<ObjectPredicate>, Vec<Register>)> {
    let filter = match atoms.pop() {
        Some(only) if atoms.is_empty() => only,
        Some(last) => {
            atoms.push(last);
            ir::ObjectFilter::AllOf(atoms)
        }
        None => ir::ObjectFilter::Any,
    };
    // The rule's permanent can be the source that the filter names.
    scope.bindings.source = SourceBinding::Available;
    let reads = filter::Reads {
        source: true,
        card_subtypes: true,
        ..filter::Reads::default()
    };
    let lowered = lowering.field("ActivationGrant", |lowering| {
        filter::lower_reading(lowering, scope, reads, &filter)
    })?;
    let readable = chosen_filter::static_inputs(&lowered.inputs)
        && lowered
            .predicate
            .as_ref()
            .is_none_or(vizier_content_magic::activation_source_predicate_is_supported);
    if !readable {
        return Err(gap(lowering, rule, "activation limit of these sources"));
    }
    let inputs = filter::registers(lowering, scope, lowered.inputs)?;
    Ok((lowered.predicate, inputs))
}
