//! `Operation::ChangeSpell`: the changes a resolving effect makes to one
//! spell, or to the next spell that a player casts (rules 601.2f and 611.2).
//! The filter owner describes the next spell.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_content_magic::GRANTED_SPELL_LINK_ROLE;
use vizier_rules::{
    CastOrigin, MAXIMUM_SPELL_CHANGES, NextSpell, Operation, Register, ResolveInstead,
    SpellAbility, SpellAffinity, SpellChange, ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability, Refused};
use super::event_subject::Role;
use super::frame::NodeAbility;
use super::group::{NodePart, PartRole};
use super::{filter, mechanic_cast, objects, players, vocabulary};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    subject: &ir::SpellSubject,
    changes: &[ir::Change],
) -> Lowered<()> {
    if let ir::SpellSubject::One(object) = subject
        && let Some(ability) = gained_rebound(changes)
    {
        return rebound_of_cast_spell(lowering, scope, operation, object, ability);
    }
    if let ir::SpellSubject::One(object) = subject
        && let Some((changes, duration)) = lasting(changes)
    {
        // A spell that becomes a permanent keeps these changes, and the
        // contribution follows it there (rule 400.7a).
        return super::continuous::create(
            lowering,
            scope,
            operation,
            &super::continuous::Effect {
                source: &ir::ObjectRef::Source,
                affected: &ir::EffectSubjects::Objects(ir::ObjectSet::One(object.clone())),
                changes,
                duration,
                evaluation: &ir::EffectEvaluation::Snapshot,
            },
        );
    }
    // The record names its operation in a program of the ability: its
    // resolution or one of its modes.
    if !resolves(scope) {
        return Err(refuse(
            lowering,
            operation,
            "spell change outside a resolution",
        ));
    }
    if changes.is_empty() || changes.len() > MAXIMUM_SPELL_CHANGES {
        return Err(refuse(
            lowering,
            operation,
            "no waiting change of this number of parts",
        ));
    }
    let next = matches!(subject, ir::SpellSubject::Next { .. });
    // A granted trigger is an ability of its own, so its record holds no
    // other change.
    let alone = changes.len() == 1;
    let counted = changes
        .iter()
        .filter_map(|change| {
            if let ir::Change::EntersWithCounters { amount, .. } = change
                && !matches!(amount, ir::Expr::Constant(_))
            {
                Some(amount)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    if counted.len() > 1 {
        return Err(refuse(lowering, operation, "two counted entry counters"));
    }
    let changes = lowering.each("changes", changes, |lowering, change| {
        lower_change(lowering, scope, change, next, alone)
    })?;
    let (inputs, next) = match subject {
        ir::SpellSubject::Next {
            spells,
            player,
            this_turn,
            from_hand,
        } => {
            let player = lowering.field("player", |lowering| {
                players::lower_player(lowering, scope, player)
            })?;
            let (predicate, words) =
                lowering.field("spells", |lowering| described(lowering, scope, spells))?;
            let mut inputs = vec![player];
            inputs.extend(words);
            (
                inputs,
                Some(NextSpell {
                    predicate,
                    this_turn: *this_turn,
                    standing: None,
                    origin: from_hand.then_some(CastOrigin::Hand),
                }),
            )
        }
        ir::SpellSubject::One(object) => {
            let spell =
                lowering.field("subject", |lowering| changed_spell(lowering, scope, object))?;
            let mut inputs = vec![spell];
            if let Some(amount) = counted.first() {
                inputs.push(lowering.field("amount", |lowering| {
                    super::values::lower_int(lowering, scope, amount)
                })?);
            }
            (inputs, None)
        }
    };
    scope.emitter.push(Operation::ChangeSpell {
        inputs,
        next,
        changes,
    });
    Ok(())
}

/// "That spell gains rebound": the only change of the instruction.
fn gained_rebound(changes: &[ir::Change]) -> Option<&ir::Ability> {
    let [ir::Change::GrantAbility(ability)] = changes else {
        return None;
    };
    matches!(
        ability.as_ref(),
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Rebound,
            cost: None,
            amount: None,
            filter: None,
        }
    )
    .then_some(ability)
}

/// A spell that is cast already gains rebound (rule 702.88a). It is no
/// characteristic: the record of the spell is read as it resolves, and the
/// linked ability casts the card later.
fn rebound_of_cast_spell(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    object: &ir::ObjectRef,
    ability: &ir::Ability,
) -> Lowered<()> {
    if !resolves(scope) {
        return Err(refuse(
            lowering,
            operation,
            "spell change outside a resolution",
        ));
    }
    let spell = lowering.field("subject", |lowering| changed_spell(lowering, scope, object))?;
    link_trigger(lowering, scope, ability, ir::Mechanic::Rebound)?;
    scope.emitter.push(Operation::ChangeSpell {
        inputs: vec![spell],
        next: None,
        changes: vec![SpellChange::GrantAbility(SpellAbility::Rebound)],
    });
    Ok(())
}

/// The changes of one spell that are changes of its characteristics, with the
/// time that they last. They are a continuous effect on the spell, not a part
/// of its record (rules 400.7a and 611.2a). A change with no stated time lasts
/// as long as the object.
fn lasting(changes: &[ir::Change]) -> Option<(&[ir::Change], &ir::Duration)> {
    if let [ir::Change::Continuing { changes, until }] = changes {
        return Some((changes, until));
    }
    changes
        .iter()
        .all(characteristic)
        .then_some((changes, &ir::Duration::Indefinite))
}

fn characteristic(change: &ir::Change) -> bool {
    use ir::Change as C;
    match change {
        C::GrantKeyword(_)
        | C::GrantAbility(_)
        | C::GrantAbilityIfAbsent(_)
        | C::ChosenAbility
        | C::LosesAbility(_)
        | C::RemoveAllAbilities
        | C::GainAbilitiesOf { .. }
        | C::Colors { .. }
        | C::ChosenColor { .. }
        | C::ColorOfMana { .. }
        | C::AllCreatureTypes
        | C::ChosenType { .. }
        | C::AddCardType(_)
        | C::RemoveCardType(_)
        | C::AddSupertype(_)
        | C::RemoveSupertype(_)
        | C::Subtypes(_)
        | C::SetCardTypes(_)
        | C::ReplaceCardTypes(_)
        | C::SetLandType(_)
        | C::LandTypes { .. }
        | C::CreatureTypesOf { .. }
        | C::AddEnchantmentType(_)
        | C::Pump { .. }
        | C::SetBasePowerToughness { .. }
        | C::SwitchPowerToughness
        | C::ReplaceWord { .. }
        | C::TextOf { .. }
        | C::SetName(_)
        | C::AddNames(_)
        | C::ChosenName => true,
        C::DoubleStats { .. }
        | C::Continuing { .. }
        | C::CantBeCountered
        | C::EntersWithCounters { .. }
        | C::SpellCost(_)
        | C::Primitive { .. }
        | C::PlayerRule(_)
        | C::Rule(_)
        | C::SetController(_)
        | C::ActivationRule(_)
        | C::CopyOf { .. }
        | C::Copiable(_)
        | C::ColorlessDamageSource
        | C::Incorporate(_) => false,
    }
}

/// "The next spell you cast this turn can be cast as though it had flash"
/// and "costs {X} less to cast" reach the engine as an effect on that spell
/// (rules 601.2f and 601.3b). `None` is any other effect.
pub(super) fn effect_on(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    subject: &ir::EffectSubject,
    effects: &[ir::Operand],
    until: Option<&ir::Duration>,
) -> Option<Lowered<()>> {
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = effects
    else {
        return None;
    };
    let waiting = match (family.as_str(), form.as_str(), subject) {
        (
            "FuturePlayerEffect",
            "MayCastTheirNextSpellThisTurnForAlternateCost",
            ir::EffectSubject::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        ) => alternative_cost(operands),
        (
            "FuturePlayerEffect",
            "MayCastTheirNextSpellThisTurnAsThoughItHadFlash"
            | "MayCastTheirNextSpellThisTurnAsThoughItHadFlashWithEffects",
            ir::EffectSubject::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        ) => flash_permission(operands),
        (
            "SpellEffect",
            "DecreaseManaCostX",
            ir::EffectSubject::NextSpell {
                spells,
                caster: ir::PlayerRef::AbilityController,
                this_turn,
                from: None,
            },
        ) => counted_reduction(operands, spells, *this_turn),
        (
            "SpellEffect",
            "ResolvesIntoHandInsteadOfGraveyard",
            ir::EffectSubject::NextSpell {
                spells,
                caster: ir::PlayerRef::AbilityController,
                this_turn,
                from,
            },
        ) => returns_to_hand(operands, spells, *this_turn, from.as_ref()),
        _ => return None,
    };
    let Some(waiting) = waiting else {
        return Some(Err(refuse(lowering, operation, "effect on the next spell")));
    };
    if !matches!(until, None | Some(ir::Duration::EndOfTurn)) {
        return Some(Err(refuse(lowering, operation, "next spell duration")));
    }
    Some(await_spell(lowering, scope, operation, waiting))
}

/// An effect that waits for one spell of the controller.
struct Waiting<'a> {
    spells: &'a ir::ObjectFilter,
    this_turn: bool,
    changes: Vec<SpellChange>,
    amount: Option<&'a ir::Expr>,
    origin: Option<CastOrigin>,
}

/// A cost that refers to the future spell is evaluated at announcement.
fn alternative_cost(operands: &[ir::Operand]) -> Option<Waiting<'_>> {
    let [ir::Operand::Filter(spells), cost] = operands else {
        return None;
    };
    if !matches!(spells, ir::ObjectFilter::Any) || !super::play_terms::life_for_mana_value(cost) {
        return None;
    }
    Some(Waiting {
        spells,
        this_turn: true,
        changes: vec![SpellChange::OfferLifeByManaValue],
        amount: None,
        origin: None,
    })
}

fn flash_permission(operands: &[ir::Operand]) -> Option<Waiting<'_>> {
    let (spells, more) = match operands {
        [ir::Operand::Filter(spells)] => (spells, None),
        [ir::Operand::Filter(spells), ir::Operand::List(more)] => (spells, Some(more)),
        _ => return None,
    };
    let mut changes = vec![SpellChange::AsThoughFlash];
    for effect in more.into_iter().flatten() {
        let ir::Operand::Term {
            family,
            form,
            operands,
        } = effect
        else {
            return None;
        };
        changes.push(
            match (family.as_str(), form.as_str(), operands.as_slice()) {
                ("SpellEffect", "CantBeCountered", []) => SpellChange::CantBeCountered,
                ("SpellEffect", "EntersWithACounter", [counter]) if one_plus_one(counter) => {
                    SpellChange::EntersWithCounters {
                        kind: vizier_rules::CounterKind::PlusOnePlusOne,
                        count: 1,
                    }
                }
                _ => return None,
            },
        );
    }
    Some(Waiting {
        spells,
        this_turn: true,
        changes,
        amount: None,
        origin: None,
    })
}

/// "Put that card into your hand instead of into your graveyard as it
/// resolves" (rules 608.2m and 614.6).
fn returns_to_hand<'a>(
    operands: &[ir::Operand],
    spells: &'a ir::ObjectFilter,
    this_turn: bool,
    from: Option<&ir::EventZone>,
) -> Option<Waiting<'a>> {
    let origin = match from {
        None => None,
        Some(ir::EventZone::Hand) => Some(CastOrigin::Hand),
        Some(
            ir::EventZone::Battlefield
            | ir::EventZone::Graveyard
            | ir::EventZone::Exile
            | ir::EventZone::Library
            | ir::EventZone::Stack
            | ir::EventZone::Command
            | ir::EventZone::Outside
            | ir::EventZone::Ante
            | ir::EventZone::PlanarDeck,
        ) => return None,
    };
    operands.is_empty().then(|| Waiting {
        spells,
        this_turn,
        changes: vec![SpellChange::ResolvesInstead(ResolveInstead::Hand)],
        amount: None,
        origin,
    })
}

pub(super) fn one_plus_one(counter: &ir::Operand) -> bool {
    matches!(counter, ir::Operand::Term { family, form, operands }
        if family == "CounterType"
            && form == "PTCounter"
            && matches!(operands.as_slice(), [ir::Operand::Integer(1), ir::Operand::Integer(1)]))
}

fn counted_reduction<'a>(
    operands: &'a [ir::Operand],
    spells: &'a ir::ObjectFilter,
    this_turn: bool,
) -> Option<Waiting<'a>> {
    let [ir::Operand::List(symbols), ir::Operand::Number(amount)] = operands else {
        return None;
    };
    // {X} is generic mana (rule 107.3).
    matches!(symbols.as_slice(), [ir::Operand::Vocabulary { family, form }]
        if family == "CostReductionSymbolX" && form == "CostReduceX")
    .then_some(Waiting {
        spells,
        this_turn,
        changes: vec![SpellChange::ReduceGenericRead],
        amount: Some(amount),
        origin: None,
    })
}

fn await_spell(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    waiting: Waiting<'_>,
) -> Lowered<()> {
    if !resolves(scope) {
        return Err(refuse(
            lowering,
            operation,
            "spell change outside a resolution",
        ));
    }
    let player = lowering.field("player", |lowering| {
        players::lower_player(lowering, scope, &ir::PlayerRef::AbilityController)
    })?;
    let (predicate, words) = lowering.field("spells", |lowering| {
        described(lowering, scope, waiting.spells)
    })?;
    // The number is read as the effect is created (rule 608.2h).
    let amount = waiting
        .amount
        .map(|amount| {
            lowering.field("amount", |lowering| {
                super::values::lower_int(lowering, scope, amount)
            })
        })
        .transpose()?;
    let mut inputs = vec![player];
    inputs.extend(words);
    inputs.extend(amount);
    scope.emitter.push(Operation::ChangeSpell {
        inputs,
        next: Some(NextSpell {
            predicate,
            this_turn: waiting.this_turn,
            standing: None,
            origin: waiting.origin,
        }),
        changes: waiting.changes,
    });
    Ok(())
}

/// Whether the program is one that resolves, where an effect can begin.
fn resolves(scope: &Scope) -> bool {
    matches!(
        scope.resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    ) || scope.spell_mode
        || scope.triggered_mode
}

fn refuse(lowering: &mut Lowering, operation: &ir::Operation, gap: &'static str) -> Refused {
    lowering.refuse("Operation", operation, NodeCapability::Engine(gap))
}

type Description = (Option<vizier_rules::ObjectPredicate>, Vec<Register>);

/// The predicate of the next spell. The engine reads it from the announced
/// spell, so the admitted atoms are those of a filtered spell cost and the
/// face-down status.
pub(super) fn described(
    lowering: &mut Lowering,
    scope: &mut Scope,
    spells: &ir::ObjectFilter,
) -> Lowered<Description> {
    let reads = filter::Reads {
        card_subtypes: true,
        ..filter::Reads::default()
    };
    let lowered = filter::lower_reading(lowering, scope, reads, spells)?;
    let readable = lowered
        .inputs
        .iter()
        .all(|input| matches!(input, filter::Input::Subtype(_)))
        && lowered
            .predicate
            .as_ref()
            .is_none_or(vizier_content_magic::next_spell_predicate_is_supported);
    if !readable {
        return Err(lowering.refuse(
            "ObjectFilter",
            spells,
            NodeCapability::Engine("no waiting change reads this description of a spell"),
        ));
    }
    let words = filter::registers(lowering, scope, lowered.inputs)?;
    Ok((lowered.predicate, words))
}

/// The one spell that the effect changes directly: the spell of a cast
/// trigger, or an announced target spell.
pub(super) fn changed_spell(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    if matches!(
        object,
        ir::ObjectRef::EventSubject | ir::ObjectRef::EventStackObject
    ) && scope.subject_role == Role::CastSpell
    {
        let emitter = &mut scope.emitter;
        return Ok(*scope
            .cast_spell
            .get_or_insert_with(|| emitter.parameter(ValueType::Object)));
    }
    // "When you cast this spell": the source is the spell that the event saw.
    if scope.subject_role == Role::OwnCast
        && super::stack_target::names_cast_spell(scope.subject_role, object)
    {
        return Ok(super::stack_target::observed_spell(scope));
    }
    if matches!(object, ir::ObjectRef::Target { .. }) {
        let spell = objects::lower_object(lowering, scope, object)?;
        if scope.bindings.spell_targets.contains(&spell) {
            return Ok(spell);
        }
    }
    Err(lowering.refuse(
        "ObjectRef",
        object,
        NodeCapability::Engine("no operand for this spell as the object of a direct change"),
    ))
}

/// Whether the linked part that a granted trigger needs is still in place.
/// Another owner that schedules a part of its own would replace it.
pub(super) fn granted_trigger_kept(scope: &Scope) -> bool {
    scope.granted_spell_trigger.is_none()
        || scope
            .scheduled
            .as_ref()
            .is_some_and(|part| part.role == PartRole::CreatedWatch(GRANTED_SPELL_LINK_ROLE))
}

/// The ability that the next spell gains, from the operands of its mechanic.
/// The engine reads each of these as the spell is cast (rules 601.2f-i).
fn granted_ability(
    lowering: &mut Lowering,
    scope: &mut Scope,
    ability: &ir::Ability,
    alone: bool,
) -> Lowered<SpellAbility> {
    let refused = |lowering: &mut Lowering| {
        lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("no waiting change grants this ability"),
        )
    };
    let ir::Ability::Mechanic {
        mechanic,
        cost: None,
        amount: None,
        filter,
    } = ability
    else {
        return Err(refused(lowering));
    };
    if let Some(filter) = filter {
        if !matches!(mechanic, ir::Mechanic::Affinity) {
            return Err(refused(lowering));
        }
        let quality = lowering.field("filter", |lowering| {
            mechanic_cast::affinity_quality(lowering, filter)
        })?;
        return Ok(SpellAbility::Affinity(match quality {
            crate::AffinityQuality::PermanentType(kind) => {
                SpellAffinity::PermanentType(kind.runtime_bit())
            }
            crate::AffinityQuality::Subtype(name) => SpellAffinity::Subtype(name),
            crate::AffinityQuality::Tokens => SpellAffinity::Tokens,
        }));
    }
    if matches!(mechanic, ir::Mechanic::Convoke) {
        return Ok(SpellAbility::Convoke);
    }
    if matches!(mechanic, ir::Mechanic::Improvise) {
        return Ok(SpellAbility::Improvise);
    }
    if matches!(mechanic, ir::Mechanic::Undaunted) {
        return Ok(SpellAbility::Undaunted);
    }
    let granted = if matches!(mechanic, ir::Mechanic::Cascade) {
        SpellAbility::Cascade
    } else if matches!(mechanic, ir::Mechanic::Storm) {
        SpellAbility::Storm
    } else if matches!(mechanic, ir::Mechanic::Demonstrate) {
        SpellAbility::Demonstrate
    } else {
        return Err(refused(lowering));
    };
    if !alone {
        return Err(refused(lowering));
    }
    link_trigger(lowering, scope, ability, *mechanic)?;
    Ok(granted)
}

/// The triggered ability of the keyword, linked to the ability that grants
/// it. Two grants of one keyword share the linked ability.
pub(super) fn link_trigger(
    lowering: &mut Lowering,
    scope: &mut Scope,
    ability: &ir::Ability,
    mechanic: ir::Mechanic,
) -> Lowered<()> {
    let refused = |lowering: &mut Lowering| {
        lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("no waiting change gives a spell this linked trigger"),
        )
    };
    if let Some(linked) = scope.granted_spell_trigger {
        return if linked == mechanic && granted_trigger_kept(scope) {
            Ok(())
        } else {
            Err(refused(lowering))
        };
    }
    if scope.scheduled.is_some() {
        return Err(refused(lowering));
    }
    let child = linked_trigger(lowering, ability)?;
    scope.scheduled = Some(Box::new(child));
    scope.granted_spell_trigger = Some(mechanic);
    Ok(())
}

/// The part that holds the triggered ability of a keyword which another
/// ability gives to spells.
pub(super) fn linked_trigger(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<NodePart> {
    let refused = |lowering: &mut Lowering| {
        lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("no waiting change gives a spell this linked trigger"),
        )
    };
    let zones = lowering.zones.take();
    let lowered = super::frame::lower_ability(lowering, ability);
    lowering.zones = zones;
    let Some(child) = linked_part(lowered?) else {
        return Err(refused(lowering));
    };
    Ok(child)
}

/// The one triggered part of `lowered`, as the ability that a rule links.
pub(super) fn linked_part(lowered: NodeAbility) -> Option<NodePart> {
    let NodeAbility::Group(mut group) = lowered else {
        return None;
    };
    if group.parts.len() != 1 || !matches!(group.parts[0].ability, NodeAbility::Triggered(_)) {
        return None;
    }
    let mut child = group.parts.remove(0);
    // The linked ability is not the keyword of a face.
    child.effects.clear();
    child.mechanic_id = None;
    child.syntax_form = None;
    child.role = PartRole::CreatedWatch(GRANTED_SPELL_LINK_ROLE);
    Some(child)
}

fn lower_change(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
    next: bool,
    alone: bool,
) -> Lowered<SpellChange> {
    let lowered = match change {
        // Only a spell that is not yet cast can gain an ability of its cast.
        ir::Change::GrantAbility(ability) if next => Some(SpellChange::GrantAbility(
            lowering.field("ability", |lowering| {
                granted_ability(lowering, scope, ability, alone)
            })?,
        )),
        ir::Change::CantBeCountered => Some(SpellChange::CantBeCountered),
        // Only a spell that is not yet cast has a cost to determine.
        // A spell change holds a fixed generic amount.
        ir::Change::SpellCost(modifier)
            if next && super::static_ability::counted_cost(modifier) =>
        {
            return Err(lowering.refuse(
                "Change",
                change,
                NodeCapability::Engine("counted amount of a spell cost change"),
            ));
        }
        ir::Change::SpellCost(ir::SpellCostModifier::Alternate { .. }) if next => {
            return Err(lowering.refuse(
                "Change",
                change,
                NodeCapability::Engine("alternative cost of the next spell"),
            ));
        }
        ir::Change::SpellCost(modifier) if next => generic_cost(modifier),
        ir::Change::EntersWithCounters { kind, amount } => {
            let kind =
                lowering.field("kind", |lowering| vocabulary::counter_kind(lowering, kind))?;
            if let ir::Expr::Constant(amount) = amount {
                u16::try_from(*amount)
                    .ok()
                    .filter(|count| *count > 0)
                    .map(|count| SpellChange::EntersWithCounters { kind, count })
            } else if !next {
                // The number is read as the effect is created (rule 608.2h).
                Some(SpellChange::EntersWithCountersRead { kind })
            } else {
                // A waiting change holds a fixed count.
                return Err(lowering.field("amount", |lowering| {
                    lowering.refuse(
                        "Expr",
                        amount,
                        NodeCapability::Engine("entry counters that a resolving ability counts"),
                    )
                }));
            }
        }
        // A cast spell has no list of gained abilities: `SpellAbility` holds
        // only abilities that work while the spell is cast.
        ir::Change::GrantAbility(_) => {
            return Err(lowering.refuse(
                "Change",
                change,
                NodeCapability::Engine("ability that a cast spell gains"),
            ));
        }
        // The change is a record on the spell, and the permanent that the
        // spell becomes is a new object (`changes_to` in the engine).
        ir::Change::Continuing { .. } => {
            return Err(lowering.refuse(
                "Change",
                change,
                NodeCapability::Engine("spell change that continues on the permanent"),
            ));
        }
        ir::Change::SpellCost(_)
        | ir::Change::GrantKeyword(_)
        | ir::Change::GrantAbilityIfAbsent(_)
        | ir::Change::Primitive { .. }
        | ir::Change::PlayerRule(_)
        | ir::Change::Rule(_)
        | ir::Change::Pump { .. }
        | ir::Change::DoubleStats { .. }
        | ir::Change::SetBasePowerToughness { .. }
        | ir::Change::AllCreatureTypes
        | ir::Change::Colors { .. }
        | ir::Change::ChosenAbility
        | ir::Change::ChosenColor { .. }
        | ir::Change::ChosenType { .. }
        | ir::Change::AddCardType(_)
        | ir::Change::RemoveCardType(_)
        | ir::Change::AddSupertype(_)
        | ir::Change::Subtypes(_)
        | ir::Change::SetCardTypes(_)
        | ir::Change::RemoveAllAbilities
        | ir::Change::SetController(_)
        | ir::Change::RemoveSupertype(_)
        | ir::Change::SwitchPowerToughness
        | ir::Change::ActivationRule(_)
        | ir::Change::LosesAbility(_)
        | ir::Change::SetLandType(_)
        | ir::Change::CopyOf { .. }
        | ir::Change::AddEnchantmentType(_)
        | ir::Change::SetName(_)
        | ir::Change::GainAbilitiesOf { .. }
        | ir::Change::ReplaceWord { .. }
        | ir::Change::Copiable(_)
        | ir::Change::LandTypes { .. }
        | ir::Change::CreatureTypesOf { .. }
        | ir::Change::AddNames(_)
        | ir::Change::ColorlessDamageSource
        | ir::Change::TextOf { .. }
        | ir::Change::Incorporate(_)
        | ir::Change::ColorOfMana { .. }
        | ir::Change::ChosenName
        | ir::Change::ReplaceCardTypes(_) => None,
    };
    lowered.ok_or_else(|| {
        lowering.refuse("Change", change, NodeCapability::Engine(unrecorded(change)))
    })
}

/// What a `SpellChange` record cannot hold of this change.
fn unrecorded(change: &ir::Change) -> &'static str {
    use ir::Change as C;
    match change {
        C::GrantKeyword(_)
        | C::GrantAbility(_)
        | C::GrantAbilityIfAbsent(_)
        | C::ChosenAbility
        | C::LosesAbility(_)
        | C::RemoveAllAbilities
        | C::GainAbilitiesOf { .. } => "keyword or ability change in a spell record",
        C::Colors { .. } | C::ChosenColor { .. } => "color change in a spell record",
        C::AllCreatureTypes
        | C::ChosenType { .. }
        | C::AddCardType(_)
        | C::RemoveCardType(_)
        | C::AddSupertype(_)
        | C::Subtypes(_)
        | C::SetCardTypes(_)
        | C::RemoveSupertype(_)
        | C::SetLandType(_)
        | C::LandTypes { .. }
        | C::CreatureTypesOf { .. }
        | C::AddEnchantmentType(_)
        | C::ReplaceCardTypes(_) => "type change in a spell record",
        C::Pump { .. }
        | C::DoubleStats { .. }
        | C::SetBasePowerToughness { .. }
        | C::SwitchPowerToughness => "power or toughness change in a spell record",
        C::ReplaceWord { .. } | C::TextOf { .. } => "text change in a spell record",
        C::SpellCost(_) => "cost change of a spell that is being cast",
        C::Primitive { .. }
        | C::PlayerRule(_)
        | C::Rule(_)
        | C::EntersWithCounters { .. }
        | C::CantBeCountered
        | C::SetController(_)
        | C::ActivationRule(_)
        | C::CopyOf { .. }
        | C::SetName(_)
        | C::Continuing { .. }
        | C::Copiable(_)
        | C::AddNames(_)
        | C::ColorlessDamageSource
        | C::Incorporate(_)
        | C::ColorOfMana { .. }
        | C::ChosenName => "change of this kind in a spell record",
    }
}

/// A constant change of the generic cost.
pub(super) fn generic_cost(modifier: &ir::SpellCostModifier) -> Option<SpellChange> {
    if let ir::SpellCostModifier::Reduce { reductions, .. } = modifier
        && let [
            ir::ManaReduction {
                color: None,
                amount: ir::Expr::Constant(amount),
            },
        ] = reductions.as_slice()
    {
        return u32::try_from(*amount)
            .ok()
            .filter(|amount| *amount > 0)
            .map(SpellChange::ReduceGeneric);
    }
    if let ir::SpellCostModifier::Increase(cost) = modifier
        && let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice()
        && let [ir::ManaSymbol::Generic(amount @ 1..)] = symbols.as_slice()
    {
        return Some(SpellChange::IncreaseGeneric(*amount));
    }
    None
}
