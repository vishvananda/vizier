//! Owner of the player acts that a static rule prohibits (rule 101.2), where
//! no older restriction holds the same rule. Each is one `EmitProhibition`
//! that the engine reads from its source while it is on the battlefield.
//!
//! An act has an owner only where the engine asks one place whether it can
//! happen. A sacrifice, a counter and a life payment have many places.
//! The other acts keep the refusal of their rule.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActivationClass, CastZone, CastZoneOwner, ObjectPredicate, Operation, Program, ProgramKind,
    ProhibitedAct, ProhibitedPlayers, Register,
};

use crate::gather::Gather as _;
use crate::oracle_node::bindings::{Scope, SourceBinding};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability, Refused};
use crate::oracle_node::emit::Emitter;
use crate::oracle_node::{chosen_filter, filter, vocabulary};

const TYPE: &str = "PlayerRule";

pub(super) fn refuse(lowering: &mut Lowering, rule: &ir::PlayerRule, gap: &'static str) -> Refused {
    lowering.refuse(TYPE, rule, NodeCapability::Engine(gap))
}

/// The class of activated abilities that a filter names, and the sources that
/// it limits the class to. The filter is one term or a conjunction of terms.
/// `None` is a filter that no class holds.
pub(in crate::oracle_node) fn activation_class(
    filter: &ir::ActivationFilter,
) -> Option<(ActivationClass, Option<&ir::ObjectFilter>)> {
    use ir::ActivationFilter as F;
    let terms = match filter {
        F::All(terms) => terms.as_slice(),
        F::Cycling
        | F::Any
        | F::Mana
        | F::Not(_)
        | F::Either(_)
        | F::Of(_)
        | F::Is(_)
        | F::HasReminderText => std::slice::from_ref(filter),
    };
    let (mut not_mana, mut not_loyalty, mut loyalty) = (false, false, false);
    let (mut cycling, mut tap_symbol) = (false, false);
    let mut sources = None;
    for term in terms {
        match term {
            F::Any => {}
            F::Cycling => cycling = true,
            F::Is(ir::StackTrait::Loyalty) => loyalty = true,
            F::Is(ir::StackTrait::TapSymbolInCost) => tap_symbol = true,
            F::Of(filter) if sources.is_none() => sources = Some(filter.as_ref()),
            F::Not(excluded) => match excluded.as_ref() {
                F::Mana | F::Is(ir::StackTrait::Mana) => not_mana = true,
                F::Is(ir::StackTrait::Loyalty) => not_loyalty = true,
                F::Cycling
                | F::Any
                | F::Not(_)
                | F::All(_)
                | F::Either(_)
                | F::Of(_)
                | F::Is(_)
                | F::HasReminderText => return None,
            },
            F::Mana | F::Is(_) | F::Of(_) | F::All(_) | F::Either(_) | F::HasReminderText => {
                return None;
            }
        }
    }
    let class = match (not_mana, not_loyalty, loyalty, cycling, tap_symbol) {
        (false, false, false, false, false) => ActivationClass::All,
        (true, false, false, false, false) => ActivationClass::NonMana,
        (true, true, false, false, false) => ActivationClass::NeitherManaNorLoyalty,
        (false, false, true, false, false) => ActivationClass::Loyalty,
        (false, false, false, true, false) => ActivationClass::Cycling,
        (false, false, false, false, true) => ActivationClass::TapSymbol,
        _ => return None,
    };
    Some((class, sources))
}

/// The players a rule names, relative to its source.
pub(super) fn prohibited(players: &ir::PlayerSet) -> Option<ProhibitedPlayers> {
    match players {
        ir::PlayerSet::All => Some(ProhibitedPlayers::EachPlayer),
        ir::PlayerSet::One(ir::PlayerRef::AbilityController) => Some(ProhibitedPlayers::Controller),
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController) => {
            Some(ProhibitedPlayers::Opponents)
        }
        ir::PlayerSet::One(ir::PlayerRef::EnchantedBy(source))
            if matches!(source.as_ref(), ir::ObjectRef::Source) =>
        {
            Some(ProhibitedPlayers::EnchantedPlayer)
        }
        ir::PlayerSet::One(..)
        | ir::PlayerSet::OpponentsOf(..)
        | ir::PlayerSet::OthersThan(..)
        | ir::PlayerSet::DamageRecipients
        | ir::PlayerSet::Intersection(..)
        | ir::PlayerSet::Matching { .. }
        | ir::PlayerSet::AtAnnouncement(..)
        | ir::PlayerSet::Union(..)
        | ir::PlayerSet::Targets(..)
        | ir::PlayerSet::DamagedBy(..)
        | ir::PlayerSet::Scoped
        | ir::PlayerSet::OpponentsAttackedBy { .. }
        | ir::PlayerSet::GainedLifeBy(..)
        | ir::PlayerSet::PlaneAffiliation { .. }
        | ir::PlayerSet::SuggestedIn(..)
        | ir::PlayerSet::RelatedPlaneAffiliation { .. } => None,
    }
}

/// "Your life total can't change": no gain and no loss of life for these
/// players.
pub(super) fn life_total_lock(players: &ir::PlayerSet) -> Option<Program> {
    let players = prohibited(players)?;
    let mut scope = Scope::default();
    scope.emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::ChangeLife(players),
        predicate: None,
        inputs: Vec::new(),
    });
    Some(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

/// The program of a prohibition this owner holds. `None` leaves the rule to
/// the caller.
pub(super) fn player_act(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
    action: &ir::PlayerAction,
) -> Lowered<Option<Program>> {
    let any = ir::ObjectFilter::Any;
    let named = match action {
        ir::PlayerAction::CastSpell {
            from,
            filter: spells,
        } => {
            let zone = match from {
                None => None,
                Some(zone) => Some(left_zone(zone).ok_or_else(|| {
                    refuse(
                        lowering,
                        rule,
                        "no prohibition reads the zone a spell is cast from",
                    )
                })?),
            };
            Named::Cast(spells, zone)
        }
        // "... from anywhere other than their hands."
        ir::PlayerAction::CastOutside(zone) => {
            let Some(zone) = cast_zone(zone) else {
                return Err(refuse(
                    lowering,
                    rule,
                    "no prohibition reads the zone a spell is cast from",
                ));
            };
            let inside = from_zone(zone, CastZoneOwner::Caster);
            Named::Cast(&any, Some(ObjectPredicate::Not(Box::new(inside))))
        }
        ir::PlayerAction::Activate(abilities) => {
            let Some((class, sources)) = activation_class(abilities) else {
                return Err(refuse(
                    lowering,
                    rule,
                    "no prohibition of these activated abilities",
                ));
            };
            Named::Activate(class, sources)
        }
        ir::PlayerAction::PlayLand { from, filter } => {
            let zone = match from {
                None => None,
                Some(zone) => Some(left_zone(zone).ok_or_else(|| {
                    refuse(
                        lowering,
                        rule,
                        "no prohibition of a land by this zone or filter",
                    )
                })?),
            };
            Named::Land(filter, zone)
        }
        // "Players can't gain life" keeps its own restriction.
        ir::PlayerAction::GainLife if !matches!(players, ir::PlayerSet::All) => {
            Named::Act(ProhibitedAct::GainLife)
        }
        ir::PlayerAction::LoseLife => Named::Act(ProhibitedAct::LoseLife),
        ir::PlayerAction::LoseGame { reason: None } => Named::Act(ProhibitedAct::LoseGame),
        ir::PlayerAction::WinGame => Named::Act(ProhibitedAct::WinGame),
        ir::PlayerAction::Draw => Named::Act(ProhibitedAct::Draw),
        ir::PlayerAction::SearchLibraries => Named::Act(ProhibitedAct::SearchLibraries),
        ir::PlayerAction::ReceiveCounters(None) => Named::Act(ProhibitedAct::GetCounters),
        ir::PlayerAction::ReceiveCounters(Some(kind))
            if vocabulary::resolved_counter(kind) == Some(crate::CounterKind::Poison) =>
        {
            Named::Act(ProhibitedAct::GetPoisonCounters)
        }
        // Each change of "players can't pay life or sacrifice creatures to
        // cast spells or activate abilities" is one rule of one kind of cost.
        ir::PlayerAction::PayLife(paying) => match cost_use(paying) {
            Some(CostUse::Spell) => Named::Act(ProhibitedAct::PayLifeForSpell),
            Some(CostUse::Ability) => Named::Act(ProhibitedAct::PayLifeForAbility),
            Some(CostUse::NonManaAbility) => Named::Act(ProhibitedAct::PayLifeForNonManaAbility),
            None => return Ok(None),
        },
        ir::PlayerAction::Sacrifice {
            objects,
            paying: Some(paying),
        } => match cost_use(paying) {
            Some(CostUse::Spell) => Named::Sacrifice(objects, ProhibitedAct::SacrificeForSpell),
            Some(CostUse::Ability) => Named::Sacrifice(objects, ProhibitedAct::SacrificeForAbility),
            Some(CostUse::NonManaAbility) | None => return Ok(None),
        },
        ir::PlayerAction::GainLife
        | ir::PlayerAction::LoseGame { reason: Some(_) }
        | ir::PlayerAction::BecomeMonarch
        | ir::PlayerAction::ReceiveCounters(Some(_))
        | ir::PlayerAction::AttackWith(..)
        | ir::PlayerAction::BlockWith(..)
        | ir::PlayerAction::AttackInto(..)
        | ir::PlayerAction::Sacrifice { paying: None, .. }
        | ir::PlayerAction::PlayCard(..)
        | ir::PlayerAction::VentureIntoDungeon
        | ir::PlayerAction::ExileObjects(..)
        | ir::PlayerAction::DiscardCards
        | ir::PlayerAction::BeTargeted(..)
        | ir::PlayerAction::AttackDefender(..)
        | ir::PlayerAction::CommitCrime
        | ir::PlayerAction::RepositionPermanents => return Ok(None),
    };
    let Some(players) = prohibited(players) else {
        return Err(refuse(
            lowering,
            rule,
            "no prohibition of this set of players",
        ));
    };
    let mut scope = Scope::default();
    let (act, (predicate, inputs)) = match named {
        Named::Act(act) => (act(players), (None, Vec::new())),
        Named::Cast(spells, zone) => {
            let (predicate, inputs) = lowering.field("CastSpell", |lowering| {
                described(lowering, &mut scope, spells, |lowering| {
                    refuse(lowering, rule, "no prohibition reads this spell filter")
                })
            })?;
            (
                ProhibitedAct::CastSpell(players),
                (both(predicate, zone), inputs),
            )
        }
        Named::Sacrifice(objects, act) => {
            let (predicate, inputs) = lowering.field("Sacrifice", |lowering| {
                described(lowering, &mut scope, objects, |lowering| {
                    refuse(lowering, rule, "sacrifice has many places")
                })
            })?;
            (act(players), (predicate, inputs))
        }
        Named::Land(lands, zone) => {
            let (predicate, inputs) = lowering.field("PlayLand", |lowering| {
                described(lowering, &mut scope, lands, |lowering| {
                    refuse(
                        lowering,
                        rule,
                        "no prohibition of a land by this zone or filter",
                    )
                })
            })?;
            (
                ProhibitedAct::PlayLand(players),
                (both(predicate, zone), inputs),
            )
        }
        Named::Activate(class, sources) => (
            ProhibitedAct::Activate(class, Some(players)),
            match sources {
                None => (None, Vec::new()),
                Some(sources) => lowering.field("Activate", |lowering| {
                    described(lowering, &mut scope, sources, |lowering| {
                        refuse(
                            lowering,
                            rule,
                            "no prohibition reads this filter of an ability's source",
                        )
                    })
                })?,
            },
        ),
    };
    scope.emitter.push(Operation::EmitProhibition {
        act,
        predicate,
        inputs,
    });
    Ok(Some(
        scope.emitter.finish(ProgramKind::ContinuousContribution),
    ))
}

/// "Spells and abilities your opponents control can't cause you to discard
/// cards or sacrifice permanents" (rule 101.2). The engine reads the
/// controller of the spell or ability where the act happens. `None` leaves
/// every other act and every other cause to the caller.
pub(super) fn opponent_cause(
    players: &ir::PlayerSet,
    action: &ir::PlayerAction,
    by: &ir::ObjectFilter,
) -> Option<Program> {
    if !matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) || !matches!(
        by,
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(
            ir::PlayerRef::AbilityController,
        ))
    ) {
        return None;
    }
    let act = if matches!(action, ir::PlayerAction::DiscardCards) {
        ProhibitedAct::MadeToDiscard(ProhibitedPlayers::Controller)
    } else if matches!(
        action,
        ir::PlayerAction::Sacrifice {
            objects: ir::ObjectFilter::Any,
            paying: None,
        }
    ) {
        ProhibitedAct::MadeToSacrifice(ProhibitedPlayers::Controller)
    } else {
        return None;
    };
    let mut scope = Scope::default();
    scope.emitter.push(Operation::EmitProhibition {
        act,
        predicate: None,
        inputs: Vec::new(),
    });
    Some(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

/// What one player prohibition names.
enum Named<'a> {
    Act(fn(ProhibitedPlayers) -> ProhibitedAct),
    /// The spells, and the test of the zone that they are cast from.
    Cast(&'a ir::ObjectFilter, Option<ObjectPredicate>),
    /// The lands, and the test of the zone that they are played from.
    Land(&'a ir::ObjectFilter, Option<ObjectPredicate>),
    Activate(ActivationClass, Option<&'a ir::ObjectFilter>),
    /// The permanents that a cost cannot sacrifice.
    Sacrifice(&'a ir::ObjectFilter, fn(ProhibitedPlayers) -> ProhibitedAct),
}

/// The kind of cost that a prohibition of a payment names.
enum CostUse {
    Spell,
    /// Each activated ability, also a mana ability.
    Ability,
    NonManaAbility,
}

/// `None` is a payment of some of the spells or abilities only.
fn cost_use(paying: &ir::ManaPayment) -> Option<CostUse> {
    match paying {
        ir::ManaPayment::Spells(ir::ObjectFilter::Any) => Some(CostUse::Spell),
        ir::ManaPayment::Abilities(ir::ObjectFilter::Any) => Some(CostUse::Ability),
        ir::ManaPayment::Abilities(ir::ObjectFilter::Not(excluded))
            if matches!(
                excluded.as_ref(),
                ir::ObjectFilter::OnStack(ir::StackTrait::Mana)
            ) =>
        {
            Some(CostUse::NonManaAbility)
        }
        ir::ManaPayment::Anything | ir::ManaPayment::Spells(_) | ir::ManaPayment::Abilities(_) => {
            None
        }
    }
}

/// Both tests, where one or both are stated.
fn both(
    first: Option<ObjectPredicate>,
    second: Option<ObjectPredicate>,
) -> Option<ObjectPredicate> {
    match (first, second) {
        (Some(first), Some(second)) => Some(ObjectPredicate::All(vec![first, second])),
        (only, None) | (None, only) => only,
    }
}

const fn from_zone(zone: CastZone, owner: CastZoneOwner) -> ObjectPredicate {
    ObjectPredicate::CastFrom {
        zone,
        owner,
        by: None,
    }
}

/// The zones that a card can be played from, as the predicate names them.
fn cast_zone(zone: &ir::EventZone) -> Option<CastZone> {
    if matches!(zone, ir::EventZone::Hand) {
        Some(CastZone::Hand)
    } else if matches!(zone, ir::EventZone::Graveyard) {
        Some(CastZone::Graveyard)
    } else if matches!(zone, ir::EventZone::Exile) {
        Some(CastZone::Exile)
    } else if matches!(zone, ir::EventZone::Library) {
        Some(CastZone::Library)
    } else {
        None
    }
}

/// "From graveyards" names every player's zone, and "from their graveyard"
/// the zone of the player who is prohibited.
fn left_zone(scope: &ir::ZoneScope) -> Option<ObjectPredicate> {
    let (zone, owner) = match scope {
        ir::ZoneScope::Shared(zone) => (zone, CastZoneOwner::Any),
        ir::ZoneScope::Players { players, zone } => {
            let owner = if matches!(players, ir::PlayerSet::All) {
                CastZoneOwner::Any
            } else if matches!(players, ir::PlayerSet::One(ir::PlayerRef::Affected)) {
                CastZoneOwner::Caster
            } else {
                return None;
            };
            (zone, owner)
        }
    };
    cast_zone(zone).map(|zone| from_zone(zone, owner))
}

/// "Creature spells can't be cast": a rule of the spells on the stack is a
/// prohibition of each player to cast one (rules 101.2 and 601.3).
pub(in crate::oracle_node) fn spells_cant_be_cast(
    lowering: &mut Lowering,
    affected: &ir::EffectSubjects,
    spells: &ir::ObjectFilter,
) -> Lowered<Program> {
    let refused = |lowering: &mut Lowering, gap| {
        lowering.refuse("ObjectSet", affected, NodeCapability::Engine(gap))
    };
    if !lowering.battlefield_only() {
        return Err(refused(
            lowering,
            "no player rule of a source outside the battlefield",
        ));
    }
    let mut scope = Scope::default();
    let (predicate, inputs) = described(lowering, &mut scope, spells, |lowering| {
        refused(lowering, "no prohibition reads this spell filter")
    })?;
    scope.emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::CastSpell(ProhibitedPlayers::EachPlayer),
        predicate,
        inputs,
    });
    Ok(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

/// "... spells can't be countered" over spells that the shared predicate
/// describes (rule 701.6a). "You control" names the players of the act, and
/// the predicate holds the rest.
pub(in crate::oracle_node) fn spells_cant_be_countered(
    lowering: &mut Lowering,
    affected: &ir::EffectSubjects,
    spells: &ir::ObjectFilter,
) -> Lowered<Program> {
    let refused = |lowering: &mut Lowering| {
        lowering.refuse(
            "ObjectSet",
            affected,
            NodeCapability::Engine("counter prohibition of a spell description"),
        )
    };
    if !lowering.battlefield_only() {
        return Err(refused(lowering));
    }
    let yours = |part: &ir::ObjectFilter| {
        matches!(
            part,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    };
    let mut players = ProhibitedPlayers::EachPlayer;
    let mut described_spells = spells.clone();
    if yours(spells) {
        players = ProhibitedPlayers::Controller;
        described_spells = ir::ObjectFilter::Any;
    } else if let ir::ObjectFilter::AllOf(parts) = spells
        && parts.iter().any(yours)
    {
        players = ProhibitedPlayers::Controller;
        let mut rest: Vec<ir::ObjectFilter> =
            parts.iter().filter(|part| !yours(part)).cloned().gather();
        described_spells = match (rest.len(), rest.pop()) {
            (1, Some(only)) => only,
            (_, last) => {
                rest.extend(last);
                ir::ObjectFilter::AllOf(rest)
            }
        };
    }
    let mut scope = Scope::default();
    let (predicate, inputs) = described(lowering, &mut scope, &described_spells, refused)?;
    scope.emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::CounterSpell(players),
        predicate,
        inputs,
    });
    Ok(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

/// "Each player can't cast more than one noncreature spell each turn": a
/// prohibition of each further spell that the filter describes (rule 101.2).
/// The engine counts no higher limit.
pub(super) fn one_spell_a_turn(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
    spells: &ir::ObjectFilter,
) -> Lowered<Program> {
    let Some(players) = prohibited(players) else {
        return Err(refuse(
            lowering,
            rule,
            "no prohibition of this set of players",
        ));
    };
    let mut scope = Scope::default();
    let (predicate, inputs) = lowering.field("CastSpell", |lowering| {
        described(lowering, &mut scope, spells, |lowering| {
            refuse(lowering, rule, "no prohibition reads this spell filter")
        })
    })?;
    scope.emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::CastAnotherSpell(players),
        predicate,
        inputs,
    });
    Ok(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

/// The predicate and inputs of the objects that a static rule describes. The
/// engine reads their characteristics as it applies the rule.
pub(super) fn described(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: &ir::ObjectFilter,
    refused: impl FnOnce(&mut Lowering) -> Refused,
) -> Lowered<(Option<ObjectPredicate>, Vec<Register>)> {
    described_for(
        lowering,
        scope,
        filter,
        vizier_content_magic::spell_cost_predicate_is_supported,
        refused,
    )
}

/// `described` for a rule whose reader answers the atoms that `reads_it`
/// accepts.
pub(super) fn described_for(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: &ir::ObjectFilter,
    reads_it: impl Fn(&ObjectPredicate) -> bool,
    refused: impl FnOnce(&mut Lowering) -> Refused,
) -> Lowered<(Option<ObjectPredicate>, Vec<Register>)> {
    // The rule's permanent supplies the entry choice that a filter names.
    scope.bindings.source = SourceBinding::Available;
    let reads = filter::Reads {
        source: true,
        card_subtypes: true,
        ..filter::Reads::default()
    };
    let lowered = filter::lower_reading(lowering, scope, reads, filter)?;
    let readable = chosen_filter::static_inputs(&lowered.inputs)
        && lowered.predicate.as_ref().is_none_or(reads_it);
    if !readable {
        return Err(refused(lowering));
    }
    let inputs = filter::registers(lowering, scope, lowered.inputs)?;
    Ok((lowered.predicate, inputs))
}

/// Each ability of each player during another player's turn (rule 602.5).
pub(super) fn activation_outside_own_turn() -> Program {
    let mut emitter = Emitter::default();
    emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::Activate(ActivationClass::All, Some(ProhibitedPlayers::NotActive)),
        predicate: None,
        inputs: Vec::new(),
    });
    emitter.finish(ProgramKind::ContinuousContribution)
}
