//! Owner of `Operation::CreatePerpetualEffect`, the changes that a digital
//! card keeps for the rest of the game. No rule of the Comprehensive Rules
//! covers them.
//!
//! Each change writes the record of every card of the set, which follows the
//! card as it changes zones. The amounts are fixed as the instruction
//! performs.
//!
//! Work: the object set once and one action for each change. An action writes
//! one row for each card of the set, at most the bound of the set.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, PerpetualCharacteristic, Register, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability, Refused};
use super::objects::Objects;
use super::{
    activation_cost, characteristic_changes, subtype_change, values, vocabulary, zone_groups,
};
use crate::CardTypeChangeMode;

/// One change of an instruction before its operands take registers.
enum Perpetual {
    PowerToughness(ir::Expr, ir::Expr),
    Keyword(crate::GrantedKeyword),
    /// The generic mana that the card's spell costs more, or less when
    /// negative.
    GenericCost(i64),
    /// Mana of any type may be spent to cast the card.
    AnyManaToCast,
    BasePowerToughness(Option<ir::Expr>, Option<ir::Expr>),
    /// A characteristic with a fixed value.
    Characteristic(PerpetualCharacteristic, i64),
    /// Creature types that the card gains.
    Subtypes(Vec<&'static str>),
    /// A quoted ability that the card gains, as the change that gives it.
    Companion(Box<ir::Change>),
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::CreatePerpetualEffect {
        objects: cards,
        changes,
    } = operation
    else {
        unreachable!("the caller selects CreatePerpetualEffect");
    };
    change_cards(lowering, scope, cards, changes)
}

/// The same changes in the form that the parser leaves as primitive terms,
/// such as "cards in your graveyard perpetually get +1/+1". `None` is another
/// effect.
pub(super) fn primitive(
    lowering: &mut Lowering,
    scope: &mut Scope,
    subject: &ir::EffectSubject,
    effects: &[ir::Operand],
) -> Option<Lowered<()>> {
    let ir::EffectSubject::Objects(cards) = subject else {
        return None;
    };
    let changes = effects
        .iter()
        .map(term_change)
        .collect::<Option<Vec<_>>>()?;
    (!changes.is_empty()).then(|| change_cards(lowering, scope, cards, &changes))
}

/// The typed change of one primitive term.
fn term_change(effect: &ir::Operand) -> Option<ir::Change> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = effect
    else {
        return None;
    };
    if family != "PerpetualEffect" {
        return None;
    }
    match (form.as_str(), operands.as_slice()) {
        ("AdjustPT", [ir::Operand::Integer(power), ir::Operand::Integer(toughness)]) => {
            Some(ir::Change::Pump {
                power: ir::Expr::Constant(*power),
                toughness: ir::Expr::Constant(*toughness),
            })
        }
        ("AddAbility", [ir::Operand::Ability(ability)]) => {
            Some(ir::Change::GrantAbility(ability.clone()))
        }
        _ => None,
    }
}

fn change_cards(
    lowering: &mut Lowering,
    scope: &mut Scope,
    cards: &ir::ObjectSet,
    changes: &[ir::Change],
) -> Lowered<()> {
    let changes = lowering.each("changes", changes, typed);
    let cards = lowering.field("objects", |lowering| {
        // A perpetual change follows a card that an earlier instruction put
        // in a hand or a library.
        if let Some(moved) = super::receipt::hidden_arrivals(scope, cards) {
            return Ok(Objects::Set(moved, MAXIMUM_BOUNDED_ITEMS));
        }
        // Cards you own across every zone (rule 400.3).
        if let Some(all) = super::any_zone::lower(lowering, scope, cards) {
            return all.map(|set| Objects::Set(set, MAXIMUM_BOUNDED_ITEMS));
        }
        // The set can be cards of a hand or a graveyard, not only permanents.
        let named = your_zone(cards);
        zone_groups::lower_objects(lowering, scope, named.as_ref().unwrap_or(cards))
    });
    let (changes, cards) = (changes?, cards?);
    let mut operands = Vec::with_capacity(changes.len());
    for change in changes {
        match change {
            Perpetual::PowerToughness(power, toughness) => {
                let power = amount(lowering, scope, &power);
                let toughness = amount(lowering, scope, &toughness);
                operands.push((
                    ActionKind::PerpetualPowerToughness,
                    vec![power?, toughness?],
                ));
            }
            Perpetual::BasePowerToughness(power, toughness) => {
                for (characteristic, value) in [
                    (PerpetualCharacteristic::BasePower, power),
                    (PerpetualCharacteristic::BaseToughness, toughness),
                ] {
                    if let Some(value) = value {
                        let value = amount(lowering, scope, &value)?;
                        operands.push(characteristic_operands(scope, characteristic, value));
                    }
                }
            }
            Perpetual::Characteristic(characteristic, value) => {
                let value = scope.emitter.constant(value);
                operands.push(characteristic_operands(scope, characteristic, value));
            }
            Perpetual::Subtypes(names) => {
                for name in names {
                    let out = scope.emitter.register(ValueType::Subtype);
                    scope.emitter.push(Operation::ConstSubtype {
                        out,
                        value: name.to_owned(),
                    });
                    operands.push((ActionKind::PerpetualSubtype, vec![out]));
                }
            }
            Perpetual::Keyword(keyword) => {
                let tag = keyword_tag(scope, keyword);
                operands.push((ActionKind::PerpetualKeyword, vec![tag]));
            }
            Perpetual::GenericCost(value) => {
                let value = scope.emitter.constant(value);
                operands.push((ActionKind::PerpetualCost, vec![value]));
            }
            Perpetual::Companion(change) => {
                let place = lowering.field("changes", |lowering| {
                    super::continuous::quoted_companion(lowering, scope, &change)
                })?;
                // The group of the printed ability gives the ordinal. A
                // negative ordinal names no ability, only the place of the
                // grant among those of the body.
                let unbound = scope.emitter.constant(-1 - place);
                operands.push((ActionKind::PerpetualAbility, vec![unbound]));
            }
            Perpetual::AnyManaToCast => {
                // The action reads no operand beside the cards.
                let unused = scope.emitter.constant(0);
                operands.push((ActionKind::PerpetualAnyMana, vec![unused]));
            }
        }
    }
    let (set, maximum) = cards.into_set(scope);
    for (kind, values) in operands {
        let inputs: Vec<Register> = std::iter::once(set).chain(values).gather();
        super::operation::apply(scope, kind, inputs, maximum);
    }
    Ok(())
}

/// "Creature cards in your graveyard" without a zone for the set itself: the
/// filter names the one zone, so the set is the cards of that zone. `None` is
/// a set whose filter does not name one zone of the controller.
fn your_zone(cards: &ir::ObjectSet) -> Option<ir::ObjectSet> {
    use ir::ObjectFilter as F;
    let ir::ObjectSet::AnyZone(filter) = cards else {
        return None;
    };
    let parts = if let F::AllOf(parts) = filter {
        parts.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let mut named = None;
    let mut rest = Vec::with_capacity(parts.len());
    for part in parts {
        if let F::InZone(scope) = part
            && let ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                ..
            } = scope
            && named.is_none()
        {
            named = Some(scope.clone());
        } else {
            rest.push(part.clone());
        }
    }
    let filter = match rest.len() {
        0 => F::Any,
        1 => rest.remove(0),
        _ => F::AllOf(rest),
    };
    Some(ir::ObjectSet::Zone {
        scope: named?,
        kind: ir::ObjectKind::Card,
        filter,
    })
}

fn amount(lowering: &mut Lowering, scope: &mut Scope, value: &ir::Expr) -> Lowered<Register> {
    lowering.field("changes", |lowering| {
        values::lower_int(lowering, scope, value)
    })
}

fn keyword_tag(scope: &mut Scope, keyword: crate::GrantedKeyword) -> Register {
    if !scope.keywords.contains(&keyword) {
        scope.keywords.push(keyword);
    }
    scope.emitter.constant(keyword.runtime_tag())
}

fn characteristic_operands(
    scope: &mut Scope,
    characteristic: PerpetualCharacteristic,
    value: Register,
) -> (ActionKind, Vec<Register>) {
    let characteristic = scope.emitter.constant(characteristic.tag());
    (
        ActionKind::PerpetualCharacteristic,
        vec![characteristic, value],
    )
}

fn typed(lowering: &mut Lowering, change: &ir::Change) -> Lowered<Perpetual> {
    match change {
        ir::Change::Pump { power, toughness } => {
            Ok(Perpetual::PowerToughness(power.clone(), toughness.clone()))
        }
        ir::Change::GrantKeyword(keyword) => lowering
            .field("GrantKeyword", |lowering| {
                super::keyword::marker(lowering, keyword)
            })
            .map(Perpetual::Keyword),
        ir::Change::GrantAbility(ability) => {
            if super::continuous::has_companion(ability) {
                return Ok(Perpetual::Companion(Box::new(change.clone())));
            }
            lowering.field("GrantAbility", |lowering| granted(lowering, ability))
        }
        ir::Change::SpellCost(modifier) => {
            lowering.field("SpellCost", |lowering| spell_cost(lowering, modifier))
        }
        ir::Change::SetBasePowerToughness { power, toughness } => Ok(
            Perpetual::BasePowerToughness(power.clone(), toughness.clone()),
        ),
        ir::Change::AddCardType(kind) => {
            let Some(kind) = vocabulary::permanent_type(kind) else {
                return Err(refuse_change(
                    lowering,
                    change,
                    "perpetual card type that no permanent type bit names",
                ));
            };
            Ok(Perpetual::Characteristic(
                PerpetualCharacteristic::AddCardTypes,
                i64::from(kind.runtime_bit()),
            ))
        }
        ir::Change::SetCardTypes(types) => card_types(lowering, change, types, false),
        ir::Change::ReplaceCardTypes(types) => card_types(lowering, change, types, true),
        ir::Change::Colors { mode, colors } => {
            let Some(mask) = super::static_ability::color_mask(colors).filter(|mask| *mask != 0)
            else {
                return Err(refuse_change(
                    lowering,
                    change,
                    "perpetual color that is not a fixed list of colors",
                ));
            };
            let characteristic = match mode {
                ir::ChangeMode::Add => PerpetualCharacteristic::AddColors,
                ir::ChangeMode::Set => PerpetualCharacteristic::SetColors,
            };
            Ok(Perpetual::Characteristic(characteristic, i64::from(mask)))
        }
        ir::Change::Subtypes(edit) => match subtype_change::lower(lowering, edit)? {
            subtype_change::Edit::Creature {
                mode: CardTypeChangeMode::RetainExisting,
                names,
            } => Ok(Perpetual::Subtypes(names)),
            subtype_change::Edit::Creature { .. }
            | subtype_change::Edit::Land(..)
            | subtype_change::Edit::Added(..)
            | subtype_change::Edit::Removed(..)
            | subtype_change::Edit::ClearCreatureTypes
            | subtype_change::Edit::ReplaceOf(..) => Err(refuse_change(
                lowering,
                change,
                "perpetual subtype change other than added creature types",
            )),
        },
        ir::Change::RemoveAllAbilities => Ok(Perpetual::Characteristic(
            PerpetualCharacteristic::LoseAllAbilities,
            0,
        )),
        ir::Change::LosesAbility(..) => Err(refuse_change(
            lowering,
            change,
            "perpetual loss of one ability: a card record names none",
        )),
        ir::Change::SwitchPowerToughness
        | ir::Change::AllCreatureTypes
        | ir::Change::RemoveCardType(..)
        | ir::Change::AddSupertype(..)
        | ir::Change::RemoveSupertype(..)
        | ir::Change::SetLandType(..)
        | ir::Change::AddEnchantmentType(..)
        | ir::Change::LandTypes { .. }
        | ir::Change::CreatureTypesOf { .. } => Err(refuse_change(
            lowering,
            change,
            "perpetual type change that no card record holds",
        )),
        ir::Change::DoubleStats { .. }
        | ir::Change::Primitive { .. }
        | ir::Change::PlayerRule(..)
        | ir::Change::Rule(..)
        | ir::Change::ChosenAbility
        | ir::Change::ChosenColor { .. }
        | ir::Change::ChosenType { .. }
        | ir::Change::SetController(..)
        | ir::Change::EntersWithCounters { .. }
        | ir::Change::CantBeCountered
        | ir::Change::ActivationRule(..)
        | ir::Change::CopyOf { .. }
        | ir::Change::SetName(..)
        | ir::Change::GainAbilitiesOf { .. }
        | ir::Change::ReplaceWord { .. }
        | ir::Change::Continuing { .. }
        | ir::Change::Copiable(..)
        | ir::Change::GrantAbilityIfAbsent(..)
        | ir::Change::AddNames(..)
        | ir::Change::ColorlessDamageSource
        | ir::Change::TextOf { .. }
        | ir::Change::Incorporate(..)
        | ir::Change::ColorOfMana { .. }
        | ir::Change::ChosenName => Err(refuse_change(
            lowering,
            change,
            "perpetual change that no card record holds",
        )),
    }
}

/// The card types of a change: the pair of artifact and creature keeps the
/// other types (rule 205.1b), and another list replaces them.
fn card_types(
    lowering: &mut Lowering,
    change: &ir::Change,
    types: &[oracle_ir_grammar::model::mtg_types::CardType],
    exact: bool,
) -> Lowered<Perpetual> {
    let (mask, mode) = characteristic_changes::set_card_types(lowering, change, types, exact)?;
    let characteristic = if mode == CardTypeChangeMode::RetainExisting {
        PerpetualCharacteristic::AddCardTypes
    } else {
        PerpetualCharacteristic::SetCardTypes
    };
    Ok(Perpetual::Characteristic(characteristic, i64::from(mask)))
}

fn refuse_change(lowering: &mut Lowering, change: &ir::Change, missing: &'static str) -> Refused {
    lowering.refuse("Change", change, NodeCapability::Engine(missing))
}

/// The registers that name a granted ability, with the place of each one
/// among the grants of the body while no printed ability is known.
fn grant_registers(operations: &[Operation]) -> Vec<Register> {
    operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ApplyAction {
                kind: ActionKind::PerpetualAbility,
                inputs,
                ..
            } = operation
            {
                inputs.get(1).copied()
            } else {
                None
            }
        })
        .gather()
}

fn place_of(value: i64) -> Option<usize> {
    usize::try_from(-1 - value).ok()
}

/// Give each perpetual grant of a program the ordinal of its companion.
pub(super) fn bind_companions(operations: &mut [Operation], printed: usize) {
    let registers = grant_registers(operations);
    for operation in operations {
        if let Operation::ConstInt { out, value } = operation
            && registers.contains(out)
        {
            if let Some(place) = place_of(*value) {
                *value = i64::from(crate::compiler_ability_grant::grant_ordinal(printed, place));
            }
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            bind_companions(then_operations, printed);
            bind_companions(else_operations, printed);
        } else if let Operation::ForEach { operations, .. } = operation {
            bind_companions(operations, printed);
        }
    }
}

/// Name each grant of one mode after the grants of the earlier modes.
pub(super) fn shift_companions(operations: &mut [Operation], earlier: usize) {
    let registers = grant_registers(operations);
    let earlier_places = i64::try_from(earlier).expect("bounded grants");
    for operation in operations {
        if let Operation::ConstInt { out, value } = operation
            && registers.contains(out)
        {
            if place_of(*value).is_some() {
                *value -= earlier_places;
            }
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            shift_companions(then_operations, earlier);
            shift_companions(else_operations, earlier);
        } else if let Operation::ForEach { operations, .. } = operation {
            shift_companions(operations, earlier);
        }
    }
}

/// The places of the grants that a program still names by place.
pub(super) fn companion_places(operations: &[Operation]) -> Vec<usize> {
    let registers = grant_registers(operations);
    let mut places = Vec::new();
    for operation in operations {
        if let Operation::ConstInt { out, value } = operation
            && registers.contains(out)
        {
            places.extend(place_of(*value));
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            places.extend(companion_places(then_operations));
            places.extend(companion_places(else_operations));
        } else if let Operation::ForEach { operations, .. } = operation {
            places.extend(companion_places(operations));
        }
    }
    places
}

/// A keyword, or a casting rule by which a card changes how its own cost is
/// paid.
fn granted(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<Perpetual> {
    if let ir::Ability::WithPresentation {
        ability: quoted, ..
    } = ability
    {
        return lowering.field("ability", |lowering| granted(lowering, quoted));
    }
    if matches!(
        ability,
        ir::Ability::Keyword(..) | ir::Ability::Mechanic { .. }
    ) {
        return super::continuous::granted_keyword_ability(lowering, ability)
            .map(Perpetual::Keyword);
    }
    if matches!(
        ability,
        ir::Ability::Casting(ir::CastingRule::SpendAsThoughAnyType)
    ) {
        return Ok(Perpetual::AnyManaToCast);
    }
    if let ir::Ability::Casting(rule) = ability
        && let Some(amount) = own_cost(rule)
    {
        return Ok(Perpetual::GenericCost(amount));
    }
    Err(lowering.refuse(
        "Ability",
        ability,
        NodeCapability::Engine("perpetual casting rule that no card record holds"),
    ))
}

/// The constant generic mana by which a card's own casting rule changes what
/// its spell costs: "costs {N} less to cast" and "costs {N} more to cast".
fn own_cost(rule: &ir::CastingRule) -> Option<i64> {
    if let ir::CastingRule::ReduceCost(reductions) = rule
        && let [
            ir::ManaReduction {
                color: None,
                amount: ir::Expr::Constant(amount),
            },
        ] = reductions.as_slice()
    {
        return (*amount > 0).then(|| -*amount);
    }
    if let ir::CastingRule::AdditionalCost {
        cost,
        optional: false,
        repetition: ir::CostRepetition::Once,
    } = rule
        && let [part] = cost.parts.as_slice()
    {
        return activation_cost::generic(part).map(i64::from);
    }
    None
}

fn spell_cost(lowering: &mut Lowering, modifier: &ir::SpellCostModifier) -> Lowered<Perpetual> {
    if let ir::SpellCostModifier::Reduce { reductions, .. } = modifier
        && let [
            ir::ManaReduction {
                color: None,
                amount: ir::Expr::Constant(amount),
            },
        ] = reductions.as_slice()
        && *amount > 0
    {
        return Ok(Perpetual::GenericCost(-*amount));
    }
    if let ir::SpellCostModifier::Increase(cost) = modifier
        && let [part] = cost.parts.as_slice()
        && let Some(amount) = activation_cost::generic(part)
    {
        return Ok(Perpetual::GenericCost(i64::from(amount)));
    }
    Err(lowering.refuse(
        "SpellCostModifier",
        modifier,
        NodeCapability::Engine("perpetual cost change that is not a constant generic amount"),
    ))
}
