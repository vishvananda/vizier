//! The affected set of a static ability that names objects outside the
//! battlefield (rules 113.6 and 613.1): "creature spells you control and
//! creature cards you own that aren't on the battlefield". The catalog states
//! the set as a zone domain, and the atoms of the filter that are no zone
//! stay atoms of the selector. The engine applies each change in its own
//! layer to every object of the domain, so one read of the characteristics
//! answers for a card in any zone.
//!
//! Work: one pass over the atoms of the filter.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_content_magic::{StaticZoneDomain, StaticZoneSubject, StaticZones};
use vizier_rules::{Operation, ProgramKind, RestrictionKind};

use super::super::context::{Lowered, Lowering, NodeCapability};
use super::{
    Affected, Atoms, Change, NodeStatic, StaticObjectRelation, TYPE, attachment, characteristics,
    selected_contribution, selection, selector,
};
use crate::gather::Gather as _;
use crate::oracle_node::emit::Emitter;
use crate::oracle_node::frame::NodeAbility;
use crate::{AbilityZone, StaticPermanentEffect as Effect};

/// The zones, the subject and the other atoms of one affected set.
struct Parsed {
    zones: StaticZones,
    subject: StaticZoneSubject,
    atoms: Vec<ir::ObjectFilter>,
}

/// "Cards in graveyards can't be the targets of spells or abilities" (rule
/// 115.4). The engine states this ban for every card of every graveyard and
/// every source, so the set and the change are read together.
pub(super) fn targeting_ban(ability: &ir::Ability) -> Option<NodeStatic> {
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(set @ ir::ObjectSet::Zone { .. }),
        changes,
    } = ability
    else {
        return None;
    };
    let every_graveyard_card = parse(set).is_some_and(|parsed| {
        parsed.zones == StaticZones::GRAVEYARD
            && parsed.subject != StaticZoneSubject::Source
            && parsed.atoms.is_empty()
    });
    if !every_graveyard_card {
        return None;
    }
    let [
        ir::Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::BeTargeted(
            ir::ObjectFilter::Any,
        ))),
    ] = changes.as_slice()
    else {
        return None;
    };
    let mut emitter = Emitter::default();
    emitter.push(Operation::EmitRestriction {
        kind: RestrictionKind::GraveyardCardsCantBeTargeted,
        inputs: Vec::new(),
    });
    Some(NodeStatic {
        contribution: None,
        effects: Vec::new(),
        program: emitter.finish(ProgramKind::ContinuousContribution),
        zones: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    })
}

/// The affected set as a zone domain. `None` is a set of permanents, or a
/// change that another owner states for these objects.
pub(super) fn lower(
    lowering: &mut Lowering,
    set: &ir::ObjectSet,
    changes: &[ir::Change],
) -> Option<Lowered<Affected>> {
    if changes.is_empty() || !changes.iter().all(characteristic) {
        return None;
    }
    let parsed = parse(set)?;
    // A base power and toughness are read of the source alone.
    let sets_numbers = changes
        .iter()
        .any(|change| matches!(change, ir::Change::SetBasePowerToughness { .. }));
    if sets_numbers && parsed.subject != StaticZoneSubject::Source {
        return None;
    }
    Some(lower_parsed(lowering, set, parsed, changes))
}

/// The affected cards of a hand or a graveyard that gain an ability. `None`
/// is another set or another change. The caller asks this only for a set that
/// no other owner names.
pub(super) fn lower_granted(
    lowering: &mut Lowering,
    set: &ir::ObjectSet,
    changes: &[ir::Change],
) -> Option<Lowered<Affected>> {
    if changes.is_empty()
        || !changes
            .iter()
            .all(|change| matches!(change, ir::Change::GrantAbility(..)))
    {
        return None;
    }
    let parsed = parse(set)?;
    // The engine reads the abilities that a card of these zones activates.
    if !StaticZones::HAND
        .union(StaticZones::GRAVEYARD)
        .contains(parsed.zones)
        || parsed.subject == StaticZoneSubject::Source
    {
        return None;
    }
    Some(lower_parsed(lowering, set, parsed, changes))
}

/// Whether the domain can take the granted ability: a card of these zones
/// has it only to activate it there (rule 113.6).
pub(super) fn takes_grant(domain: StaticZoneDomain, ability: &NodeAbility) -> bool {
    if super::super::casting_grant::is_casting(ability) {
        return domain.zones.contains(StaticZones::GRAVEYARD);
    }
    let primary = attachment::printed_part(ability).unwrap_or(ability);
    // A graveyard card is asked for its dredge as its owner would draw.
    if matches!(primary, NodeAbility::Static(node) if super::super::granted_static::is_read(node)
        && node.zones.as_deref() == Some(&[AbilityZone::Graveyard]))
    {
        return domain.zones.contains(StaticZones::GRAVEYARD);
    }
    let NodeAbility::Activated(activation) = primary else {
        return false;
    };
    match activation.activation.zones.as_deref() {
        Some([AbilityZone::Hand]) => domain.zones.contains(StaticZones::HAND),
        Some([AbilityZone::Graveyard]) => domain.zones.contains(StaticZones::GRAVEYARD),
        Some(_) | None => false,
    }
}

/// The changes that the zone domain carries: types, colors, the base
/// numbers that a card defines for itself, and the keywords that a spell or a
/// card uses where it is: flash at a cast and lifelink as it deals damage
/// (rules 702.8a and 702.15b).
fn characteristic(change: &ir::Change) -> bool {
    matches!(
        change,
        ir::Change::SetBasePowerToughness { .. }
            | ir::Change::GrantKeyword(ir::Keyword::Flash | ir::Keyword::Lifelink)
    ) || selection::types_or_colors(change)
}

/// The zones that one scope names. `None` is a zone with no characteristics
/// that a static ability changes.
fn zone(zone: &ir::EventZone) -> Option<StaticZones> {
    match zone {
        ir::EventZone::Battlefield => Some(StaticZones::BATTLEFIELD),
        ir::EventZone::Graveyard => Some(StaticZones::GRAVEYARD),
        ir::EventZone::Hand => Some(StaticZones::HAND),
        ir::EventZone::Library => Some(StaticZones::LIBRARY),
        ir::EventZone::Exile => Some(StaticZones::EXILE),
        ir::EventZone::Stack => Some(StaticZones::STACK),
        ir::EventZone::Command => Some(StaticZones::COMMAND),
        ir::EventZone::Ante | ir::EventZone::Outside | ir::EventZone::PlanarDeck => None,
    }
}

const EVERY_ZONE: u8 = StaticZones::OFF_BATTLEFIELD.bits() | StaticZones::BATTLEFIELD.bits();

fn parse(set: &ir::ObjectSet) -> Option<Parsed> {
    let (mut bits, mut subject, filter, owners) = if let ir::ObjectSet::AnyZone(filter) = set {
        (EVERY_ZONE, StaticZoneSubject::Objects, filter, None)
    } else if let ir::ObjectSet::Zone {
        scope,
        kind,
        filter,
    } = set
    {
        let (zones, owners) = match scope {
            ir::ZoneScope::Shared(named) => (zone(named)?, None),
            ir::ZoneScope::Players {
                zone: named,
                players,
            } => (zone(named)?, Some(players)),
        };
        // A set of permanents alone has its own owner.
        if zones == StaticZones::BATTLEFIELD {
            return None;
        }
        let subject = match kind {
            ir::ObjectKind::Card => StaticZoneSubject::Cards,
            ir::ObjectKind::Spell | ir::ObjectKind::Any => StaticZoneSubject::Objects,
            ir::ObjectKind::Permanent | ir::ObjectKind::Ability => return None,
        };
        (zones.bits(), subject, filter, owners)
    } else {
        return None;
    };
    let mut atoms = Vec::new();
    match owners {
        None | Some(ir::PlayerSet::All) => {}
        // Only a card of a private zone or a graveyard has this scope, and
        // it is in its owner's zone (rule 400.3).
        Some(players) => atoms.push(ir::ObjectFilter::OwnedBy(players.clone())),
    }
    let mut conjuncts = Vec::new();
    selection::flatten(filter, &mut conjuncts);
    for conjunct in conjuncts {
        if let ir::ObjectFilter::Any = conjunct {
        } else if let ir::ObjectFilter::IsCard = conjunct {
            if subject == StaticZoneSubject::Objects {
                subject = StaticZoneSubject::Cards;
            }
        } else if let ir::ObjectFilter::SameObject(ir::ObjectRef::Source) = conjunct {
            subject = StaticZoneSubject::Source;
        } else if let ir::ObjectFilter::InZone(ir::ZoneScope::Shared(named)) = conjunct {
            bits &= zone(named)?.bits();
        } else if let ir::ObjectFilter::Not(inner) = conjunct {
            if let ir::ObjectFilter::InZone(ir::ZoneScope::Shared(named)) = inner.as_ref() {
                bits &= !zone(named)?.bits();
            } else {
                atoms.push(conjunct.clone());
            }
        } else {
            atoms.push(conjunct.clone());
        }
    }
    let zones = StaticZones::from_bits(bits).filter(|zones| zones.leaves_the_battlefield())?;
    Some(Parsed {
        zones,
        subject,
        atoms,
    })
}

fn lower_parsed(
    lowering: &mut Lowering,
    set: &ir::ObjectSet,
    parsed: Parsed,
    changes: &[ir::Change],
) -> Lowered<Affected> {
    let Parsed {
        zones,
        subject,
        atoms: conjuncts,
    } = parsed;
    let refuse = |lowering: &mut Lowering, gap: &'static str| {
        lowering.refuse("ObjectSet", set, NodeCapability::Engine(gap))
    };
    let mut atoms = Atoms::default();
    let mut residual = Vec::new();
    for conjunct in conjuncts {
        // The selector states a type, a subtype, a supertype, a color and a
        // controller; the shared predicate states the rest.
        let stated = matches!(
            conjunct,
            ir::ObjectFilter::CardType(_)
                | ir::ObjectFilter::Subtype(_)
                | ir::ObjectFilter::AnyOf(_)
                | ir::ObjectFilter::Supertype(_)
                | ir::ObjectFilter::Color(_)
                | ir::ObjectFilter::ControlledBy(_)
        );
        let mut next = atoms.clone();
        if stated
            && lowering
                .trial(|lowering| next.add(lowering, &conjunct, false))
                .is_some()
        {
            atoms = next;
        } else {
            residual.push(conjunct);
        }
    }
    // Only a spell and a permanent have a controller (rule 109.4).
    let controlled = StaticZones::STACK.union(StaticZones::BATTLEFIELD);
    if atoms.controller.is_some() && !controlled.contains(zones) {
        return Err(refuse(
            lowering,
            "controller of a card outside the battlefield",
        ));
    }
    // Outside the battlefield the described objects are cards and spells,
    // which have spell subtypes too (rule 205.3k).
    let spells = !zones.contains(StaticZones::BATTLEFIELD);
    let predicate = match residual.len() {
        0 => None,
        1 => selection::predicate_of(lowering, &residual.remove(0), changes, spells)?,
        _ => {
            let filter = ir::ObjectFilter::AllOf(residual);
            selection::predicate_of(lowering, &filter, changes, spells)?
        }
    };
    let types = std::mem::take(&mut atoms.types);
    atoms.relation = Some(StaticObjectRelation::InZones(StaticZoneDomain {
        zones,
        subject,
    }));
    let mut selected = selector(types, atoms);
    selected.predicate = predicate;
    Ok(Affected::Selector(Box::new(selected)))
}

/// The one program of the changes over a zone domain, or `None` for another
/// affected set.
pub(super) fn combine(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    affected: &Affected,
    changes: &[Change],
) -> Option<Lowered<NodeStatic>> {
    let Affected::Selector(selected) = affected else {
        return None;
    };
    selected.object_relation.zone_domain()?;
    // The grant owner gives each ability a definition of its own.
    if changes
        .iter()
        .all(|change| matches!(change, Change::Grant(..)))
    {
        return None;
    }
    let effects = changes
        .iter()
        .map(characteristics::effects)
        .gather::<Option<Vec<_>>>()
        .map(|effects| effects.into_iter().flatten().gather::<Vec<_>>())
        .filter(|effects| {
            !effects.is_empty()
                && effects.len() <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
                && effects.iter().all(carried)
        });
    Some(match effects {
        Some(effects) => Ok(selected_contribution(
            (**selected).clone(),
            crate::compiler_static_selected::static_selected_permanent_effects_program(&effects),
            Vec::new(),
            false,
        )),
        None => Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("change of objects outside the battlefield"),
        )),
    })
}

/// The effects that the engine applies to a card or a spell.
fn carried(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::ChangeCardTypes { .. }
            | Effect::SourceChosenSubtype { .. }
            | Effect::GrantSupertype(_)
            | Effect::RemoveSupertype(_)
            | Effect::SetColors(_)
            | Effect::AddColor(_)
            | Effect::SetBasePowerToughness { .. }
            | Effect::GrantKeyword(crate::GrantedKeyword::Flash | crate::GrantedKeyword::Lifelink)
    )
}
