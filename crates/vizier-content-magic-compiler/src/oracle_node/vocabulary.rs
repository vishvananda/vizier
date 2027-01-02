//! Owners of Oracle vocabularies: each resolves a printed word to the
//! engine's typed identity by name.

use crate::gather::Gather as _;
use oracle_ir::counter::{CounterKind as OracleCounter, CounterName};
use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::{CardType, LandType, SubType, SuperType};
use vizier_content_magic::ManaColor;
use vizier_rules::CounterKind;

use super::context::{Lowered, Lowering, NodeCapability};
use crate::{
    BasicLandType, NumberExpr, TargetSpecComparison, TargetSpecNumericComparison,
    TargetSpecNumericValue, TargetSpecObjectRole, TargetSpecPredicate,
};

pub(crate) fn controlled_creature_subtype(sources: &ir::ObjectFilter) -> Option<&'static str> {
    use ir::{ObjectFilter, PlayerRef, PlayerSet};
    let ObjectFilter::AllOf(filters) = sources else {
        return None;
    };
    let ([
        ObjectFilter::Subtype(subtype),
        ObjectFilter::ControlledBy(players),
    ]
    | [
        ObjectFilter::ControlledBy(players),
        ObjectFilter::Subtype(subtype),
    ]) = filters.as_slice()
    else {
        return None;
    };
    matches!(players, PlayerSet::One(PlayerRef::AbilityController))
        .then(|| creature_type_name(subtype))?
}

/// Protection that exempts only its granting Aura (rule 702.16).
pub(crate) fn protection_except_source(
    ability: &ir::Ability,
    chosen_color: bool,
) -> Option<vizier_content_magic::PermanentSetColor> {
    use vizier_content_magic::{ManaColor, PermanentSetColor};
    let ir::Ability::ProtectionExcept {
        from,
        keeps: ir::ObjectSet::One(ir::ObjectRef::Source),
    } = ability
    else {
        return None;
    };
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = from.as_ref()
    else {
        return None;
    };
    if family != "Protectable" || form != "FromColor" {
        return None;
    }
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = operands.as_slice()
    else {
        return None;
    };
    if family != "ProtectableColor" {
        return None;
    }
    let color = match (form.as_str(), operands.as_slice()) {
        ("TheChosenColor", []) if chosen_color => PermanentSetColor::SourceChosenColor { slot: 0 },
        ("Colors", [ir::Operand::Vocabulary { family, form }]) if family == "Color" => {
            PermanentSetColor::Constant(match form.as_str() {
                "White" => ManaColor::White,
                "Blue" => ManaColor::Blue,
                "Black" => ManaColor::Black,
                "Red" => ManaColor::Red,
                "Green" => ManaColor::Green,
                _ => return None,
            })
        }
        _ => return None,
    };
    Some(color)
}

/// A basic land of a named type must have both the supertype and subtype.
pub(crate) fn attached_basic_land(filter: &ir::ObjectFilter) -> Option<BasicLandType> {
    use ir::ObjectFilter::{AllOf, Subtype, Supertype};
    let AllOf(filters) = filter else { return None };
    let ([Supertype(SuperType::Basic), Subtype(kind)]
    | [Subtype(kind), Supertype(SuperType::Basic)]) = filters.as_slice()
    else {
        return None;
    };
    let name = basic_land_type_name(kind)?;
    BasicLandType::ALL
        .into_iter()
        .find(|kind| kind.oracle_name() == name)
}

/// Resolve "another" relative to the named permanent. The other creature
/// excludes the host. The other Aura excludes the source (rule 303.4).
pub(crate) fn other_on_host(objects: &ir::ObjectSet) -> Option<crate::EffectCondition> {
    use ir::{
        EventZone, ObjectFilter as Filter, ObjectKind, ObjectRef, ObjectSet, PlayerRef, PlayerSet,
        ZoneScope,
    };
    fn excluding(filters: &[Filter]) -> Option<(&Filter, &ObjectRef)> {
        match filters {
            [kind, Filter::Not(other)] | [Filter::Not(other), kind] => {
                if let Filter::SameObject(excluded) = other.as_ref() {
                    return Some((kind, excluded));
                }
                None
            }
            _ => None,
        }
    }
    let host = |object: &ObjectRef| matches!(object, ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ObjectRef::Source));
    if let ObjectSet::Zone {
        scope:
            ZoneScope::Players {
                zone: EventZone::Battlefield,
                players: PlayerSet::One(PlayerRef::ControllerOf(object)),
            },
        kind: ObjectKind::Permanent,
        filter: Filter::AllOf(filters),
    } = objects
        && host(object)
        && let Some((Filter::CardType(CardType::Creature), excluded)) = excluding(filters)
        && host(excluded)
    {
        return Some(
            crate::EffectCondition::AttachedObjectControllerControlsAnother(
                crate::PermanentType::Creature,
            ),
        );
    }
    if let ObjectSet::Matching {
        objects,
        filter: Filter::AttachedTo(target),
    } = objects
        && matches!(target.as_ref(), Filter::SameObject(object) if host(object))
        && let ObjectSet::Zone {
            scope: ZoneScope::Shared(EventZone::Battlefield),
            kind: ObjectKind::Permanent,
            filter: Filter::AllOf(filters),
        } = objects.as_ref()
        && let Some((Filter::Subtype(SubType::Aura), ObjectRef::Source)) = excluding(filters)
    {
        return Some(crate::EffectCondition::AttachedObjectHasOtherAura);
    }
    None
}

pub(crate) fn own_commander(filter: &ir::ObjectFilter) -> bool {
    use ir::{ObjectFilter, ObjectState, PlayerRef, PlayerSet};
    matches!(filter, ObjectFilter::AllOf(filters) if matches!(filters.as_slice(),
        [ObjectFilter::State(ObjectState::Commander), ObjectFilter::OwnedBy(PlayerSet::One(PlayerRef::AbilityController))]
            | [ObjectFilter::OwnedBy(PlayerSet::One(PlayerRef::AbilityController)), ObjectFilter::State(ObjectState::Commander)]))
}

/// Separate a spell's characteristics from its announced targets (601.2c).
pub(crate) fn spell_and_target(
    filters: &[ir::ObjectFilter],
) -> Option<(&ir::ObjectFilter, crate::PermanentType)> {
    use ir::{ObjectFilter::TargetsAny, ObjectSet, Recipients};
    let ([kind, TargetsAny(recipients)] | [TargetsAny(recipients), kind]) = filters else {
        return None;
    };
    let Recipients::Objects(ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::CardType(target),
    }) = recipients.as_ref()
    else {
        return None;
    };
    Some((kind, permanent_type(target)?))
}

/// Mentor compares the two attackers' power at announcement and again
/// at resolution. The target can belong to any player (rule 702.134).
pub(crate) fn mentor_target() -> crate::TargetSpec {
    use crate::{
        PermanentType, TargetSpecCharacteristic, TargetSpecCharacteristicComparison,
        TargetSpecControllerRelation, TargetSpecOwnerRelation,
    };
    crate::ability_spec::one(TargetSpecPredicate::PermanentCharacteristics {
        required_types: vec![PermanentType::Creature],
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: Vec::new(),
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: TargetSpecControllerRelation::Any,
        owner: TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: Some(true),
        exclude_source: false,
        comparisons: vec![TargetSpecCharacteristicComparison {
            target: TargetSpecCharacteristic::Power,
            comparison: TargetSpecComparison::LessThan,
            source: TargetSpecCharacteristic::Power,
        }],
    })
}

/// Numeric death filters use the characteristics and counters from the
/// same departing creature, including simultaneous zone changes (603.10a).
pub(super) fn death_numeric_predicate(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    use ir::{Comparison as C, Expr::Constant, NumberTest, ObjectFilter};
    let required_types = vec![crate::PermanentType::Creature];
    let (value, comparison, operand) = match filter {
        ObjectFilter::Property {
            property: ir::Property::Toughness,
            test:
                NumberTest::Compare {
                    comparison,
                    value: Constant(n),
                },
        } => (TargetSpecNumericValue::Toughness, comparison, *n),
        ObjectFilter::Counters {
            kind: Some(kind),
            comparison,
            value: Constant(n),
        } => (
            TargetSpecNumericValue::Counter(resolved_counter(kind)?),
            comparison,
            *n,
        ),
        ObjectFilter::ExiledWith(_)
        | ObjectFilter::Primitive { .. }
        | ObjectFilter::Condition(_)
        | ObjectFilter::Cast { .. }
        | ObjectFilter::EnteredFrom(_)
        | ObjectFilter::HasKeywordFamily(_)
        | ObjectFilter::TargetsAny(_)
        | ObjectFilter::OnStack(_)
        | ObjectFilter::AbilityOf(_)
        | ObjectFilter::HasActivatedAbility(_)
        | ObjectFilter::InSet(_)
        | ObjectFilter::Name(_)
        | ObjectFilter::InZone(_)
        | ObjectFilter::BlockedByObject(_)
        | ObjectFilter::AttackingDefender(_)
        | ObjectFilter::Chosen(_)
        | ObjectFilter::IsCard
        | ObjectFilter::Any
        | ObjectFilter::AllOf(_)
        | ObjectFilter::AnyOf(_)
        | ObjectFilter::Not(_)
        | ObjectFilter::CardType(_)
        | ObjectFilter::Supertype(_)
        | ObjectFilter::Subtype(_)
        | ObjectFilter::Color(_)
        | ObjectFilter::Colorless
        | ObjectFilter::HasKeyword(_)
        | ObjectFilter::ControlledBy(_)
        | ObjectFilter::OwnedBy(_)
        | ObjectFilter::SameObject(_)
        | ObjectFilter::SharesNameWith(_)
        | ObjectFilter::Property { .. }
        | ObjectFilter::Counters { .. }
        | ObjectFilter::Token
        | ObjectFilter::Tapped
        | ObjectFilter::Attacking
        | ObjectFilter::Blocking
        | ObjectFilter::Modified
        | ObjectFilter::DamagedBy(_)
        | ObjectFilter::Shares { .. }
        | ObjectFilter::SharesNameWithAny(_)
        | ObjectFilter::SharesNameWithAnother(_)
        | ObjectFilter::DealtExcessBy(_)
        | ObjectFilter::ArrivedThisTurn { .. }
        | ObjectFilter::MadeBy(_)
        | ObjectFilter::SharesWithAny { .. }
        | ObjectFilter::SharesWithEach { .. }
        | ObjectFilter::WasAttachedTo(_)
        | ObjectFilter::State(_)
        | ObjectFilter::AttachedTo(_)
        | ObjectFilter::BlockingObject(_)
        | ObjectFilter::NthCast { .. }
        | ObjectFilter::KickedWith(_)
        | ObjectFilter::HasAttached(_)
        | ObjectFilter::AttachedToPlayer(_)
        | ObjectFilter::Extreme { .. }
        | ObjectFilter::ManaSpentFrom(_)
        | ObjectFilter::SharesColorWith(_)
        | ObjectFilter::ChosenFilter
        | ObjectFilter::SharesColorWithAny(_)
        | ObjectFilter::History { .. }
        | ObjectFilter::ManaSpent { .. }
        | ObjectFilter::AlternateCostPaid(_)
        | ObjectFilter::ManaCostIs(_)
        | ObjectFilter::ManaSymbolInCost(_)
        | ObjectFilter::BlockingAny(_)
        | ObjectFilter::BlockedByAny(_)
        | ObjectFilter::PairedWith(_)
        | ObjectFilter::BandedWith(_)
        | ObjectFilter::AttachedCount { .. }
        | ObjectFilter::ProtectedBy(_)
        | ObjectFilter::NameFirstPrintedIn(_)
        | ObjectFilter::InStartingDeck(_)
        | ObjectFilter::CanTargetOnly(_)
        | ObjectFilter::WouldDestroy(_)
        | ObjectFilter::TargetableBy(_)
        | ObjectFilter::CouldEnchant(_)
        | ObjectFilter::CouldProduce(_)
        | ObjectFilter::CouldProduceManaOf(_)
        | ObjectFilter::ExiledBy { .. }
        | ObjectFilter::Noted(_)
        | ObjectFilter::ChosenBy { .. }
        | ObjectFilter::ChosenOn { .. }
        | ObjectFilter::DraftNoted(_)
        | ObjectFilter::InPile(_)
        | ObjectFilter::InSector(_)
        | ObjectFilter::NthChosen(_)
        | ObjectFilter::AttackingSame(_)
        | ObjectFilter::CastFromAmong(_)
        | ObjectFilter::SharesTypeFrom { .. }
        | ObjectFilter::SameCard(_)
        | ObjectFilter::SharesMostCommonColor(_)
        | ObjectFilter::TargetCount(..)
        | ObjectFilter::MostCommonCreatureTypeIn(_)
        | ObjectFilter::SharesColorWithMana(_)
        | ObjectFilter::ManaCostPayableWith(_)
        | ObjectFilter::TargetedBy(_)
        | ObjectFilter::ColorOutsideCommanderIdentity(_)
        | ObjectFilter::CouldBeEnchantedBy(_)
        | ObjectFilter::CreatedWith(_)
        | ObjectFilter::AssimilatedWith(_)
        | ObjectFilter::CommanderOf(_)
        | ObjectFilter::NameMatches(_)
        | ObjectFilter::RepresentsCharacter(_)
        | ObjectFilter::PrintingHas(_)
        | ObjectFilter::CastPaymentParticipant { .. }
        | ObjectFilter::HasUnsharedCreatureTypeFrom { .. }
        | ObjectFilter::RepresentsAnimal(_)
        | ObjectFilter::RepresentsCharacterTrait(_)
        | ObjectFilter::NameFromChoice(_)
        | ObjectFilter::IllustratedByChoice(_)
        | ObjectFilter::SharesPlaneAffiliationColor { .. }
        | ObjectFilter::HasReminderText
        | ObjectFilter::MatchesAnyCreatureType { .. }
        | ObjectFilter::ControlledContinuouslySince { .. }
        | ObjectFilter::HasDefinedCharacteristics
        | ObjectFilter::HasBasicLandType => {
            return permanent_numeric_predicate(required_types, filter);
        }
    };
    let (comparison, operand) = match comparison {
        C::Greater => (
            TargetSpecComparison::GreaterThanOrEqual,
            operand.checked_add(1)?,
        ),
        C::GreaterOrEqual => (TargetSpecComparison::GreaterThanOrEqual, operand),
        C::Equal => (TargetSpecComparison::Equal, operand),
        C::Less => (TargetSpecComparison::LessThan, operand),
        C::LessOrEqual => (TargetSpecComparison::LessThanOrEqual, operand),
        C::NotEqual | C::SameParity | C::DifferentParity => return None,
    };
    Some(TargetSpecPredicate::ObjectNumericComparison(
        TargetSpecNumericComparison {
            role: TargetSpecObjectRole::Permanent,
            required_types,
            value,
            comparison,
            operand: NumberExpr::Constant(operand),
        },
    ))
}

/// A fixed numeric constraint on an observed permanent or announced target.
pub(crate) fn permanent_numeric_predicate(
    required_types: Vec<crate::PermanentType>,
    filter: &ir::ObjectFilter,
) -> Option<TargetSpecPredicate> {
    use ir::{Expr::Constant, NumberTest, ObjectFilter};
    let ObjectFilter::Property {
        property,
        test:
            NumberTest::Compare {
                comparison,
                value: Constant(operand),
            },
    } = filter
    else {
        return None;
    };
    numeric_predicate(
        TargetSpecObjectRole::Permanent,
        required_types,
        property,
        comparison,
        NumberExpr::Constant(*operand),
    )
}

pub(super) fn announced_numeric_predicate(
    role: TargetSpecObjectRole,
    required_types: Vec<crate::PermanentType>,
    filter: &ir::ObjectFilter,
) -> Option<TargetSpecPredicate> {
    let ir::ObjectFilter::Property {
        property,
        test:
            ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::AnnouncedX,
            },
    } = filter
    else {
        return None;
    };
    numeric_predicate(
        role,
        required_types,
        property,
        comparison,
        NumberExpr::Variable(crate::NumberVariable::ChosenX),
    )
}

fn numeric_predicate(
    role: TargetSpecObjectRole,
    required_types: Vec<crate::PermanentType>,
    property: &ir::Property,
    comparison: &ir::Comparison,
    operand: NumberExpr,
) -> Option<TargetSpecPredicate> {
    use ir::{Comparison, Property};
    let value = match property {
        Property::ManaValue => TargetSpecNumericValue::ManaValue,
        Property::Power if required_types.as_slice() == [crate::PermanentType::Creature] => {
            TargetSpecNumericValue::Power
        }
        Property::SpellX
        | Property::ColorCount
        | Property::Power
        | Property::Toughness
        | Property::BasePower
        | Property::BaseToughness
        | Property::Loyalty
        | Property::Intensity
        | Property::TotalPowerAndToughness
        | Property::CreatureTypeCount
        | Property::CardTypeCount
        | Property::ColorSymbolCount
        | Property::ExiledCount
        | Property::CrewCount
        | Property::SubtypeCount
        | Property::SupertypeCount
        | Property::ToxicValue
        | Property::BushidoValue
        | Property::RegenerationsThisTurn
        | Property::GenericManaInCost
        | Property::ManaColorsCouldProduce
        | Property::CounterCount => return None,
    };
    let comparison = match comparison {
        Comparison::Equal => TargetSpecComparison::Equal,
        Comparison::Less => TargetSpecComparison::LessThan,
        Comparison::LessOrEqual => TargetSpecComparison::LessThanOrEqual,
        Comparison::GreaterOrEqual => TargetSpecComparison::GreaterThanOrEqual,
        Comparison::NotEqual
        | Comparison::Greater
        | Comparison::SameParity
        | Comparison::DifferentParity => return None,
    };
    Some(TargetSpecPredicate::ObjectNumericComparison(
        TargetSpecNumericComparison {
            role,
            required_types,
            value,
            comparison,
            operand,
        },
    ))
}

/// The engine counter kind an Oracle counter names. A power/toughness
/// counter prints its signed modifiers, as "+1/+1" or "-0/-1"; a named
/// counter prints its words in lower case, as "double strike".
pub fn counter_kind(lowering: &mut Lowering, kind: &OracleCounter) -> Lowered<CounterKind> {
    resolved_counter(kind)
        .ok_or_else(|| lowering.refuse("CounterKind", kind, NodeCapability::Engine("counter kind")))
}

pub(super) fn resolved_counter(kind: &OracleCounter) -> Option<CounterKind> {
    let name = match kind {
        OracleCounter::PowerToughness(power, toughness) => {
            let sign = if *power < 0 || (*power == 0 && *toughness < 0) {
                '-'
            } else {
                '+'
            };
            let toughness_sign = if *toughness < 0 { '-' } else { '+' };
            Some(format!(
                "{sign}{}/{toughness_sign}{}",
                power.unsigned_abs(),
                toughness.unsigned_abs()
            ))
        }
        OracleCounter::Named(name) => counter_words(name),
    };
    name.and_then(|name| {
        CounterKind::ALL
            .iter()
            .copied()
            .find(|kind| kind.source_name() == name)
    })
}

/// The printed words of a named counter: `DoubleStrikeCounter` is
/// "double strike". A custom name prints as written.
fn counter_words(name: &CounterName) -> Option<String> {
    if matches!(name, CounterName::DontCounter) {
        return Some("don't".to_owned());
    }
    match serde_json::to_value(name).ok()? {
        serde_json::Value::String(variant) => {
            let stem = variant.strip_suffix("Counter")?;
            let mut words = String::new();
            for character in stem.chars() {
                if character.is_ascii_uppercase() && !words.is_empty() {
                    words.push(' ');
                }
                words.push(character.to_ascii_lowercase());
            }
            Some(words)
        }
        serde_json::Value::Object(custom) => custom
            .get("Custom")
            .and_then(serde_json::Value::as_str)
            .map(str::to_lowercase),
        serde_json::Value::Null
        | serde_json::Value::Bool(_)
        | serde_json::Value::Number(_)
        | serde_json::Value::Array(_) => None,
    }
}

/// The engine mana kind of a fixed Oracle mana color. A chosen color is
/// read from a binding, which the caller owns.
pub fn mana_kind(lowering: &mut Lowering, color: &ir::ManaColor) -> Lowered<crate::ManaKind> {
    fixed_mana_kind(color).ok_or_else(|| {
        lowering.refuse(
            "ManaColor",
            color,
            NodeCapability::Engine("a chosen color in this place"),
        )
    })
}

pub(crate) fn fixed_mana_kind(color: &ir::ManaColor) -> Option<crate::ManaKind> {
    Some(match color {
        ir::ManaColor::White => crate::ManaKind::White,
        ir::ManaColor::Blue => crate::ManaKind::Blue,
        ir::ManaColor::Black => crate::ManaKind::Black,
        ir::ManaColor::Red => crate::ManaKind::Red,
        ir::ManaColor::Green => crate::ManaKind::Green,
        ir::ManaColor::Colorless => crate::ManaKind::Colorless,
        ir::ManaColor::Chosen => return None,
    })
}

/// The one kind of mana that an event or a rule names with its symbol.
pub(super) fn produced_kind(mana: &ir::Operand) -> Option<crate::ManaKind> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = mana
    else {
        return None;
    };
    if family != "ManaProduce" || !operands.is_empty() {
        return None;
    }
    Some(match form.as_str() {
        "ManaProduceW" => crate::ManaKind::White,
        "ManaProduceU" => crate::ManaKind::Blue,
        "ManaProduceB" => crate::ManaKind::Black,
        "ManaProduceR" => crate::ManaKind::Red,
        "ManaProduceG" => crate::ManaKind::Green,
        "ManaProduceC" => crate::ManaKind::Colorless,
        _ => return None,
    })
}

/// The color of a fixed Oracle color word. Colorless is no color.
pub fn color(lowering: &mut Lowering, color: &ir::ManaColor) -> Lowered<Option<ManaColor>> {
    if matches!(color, ir::ManaColor::Chosen) {
        return Err(lowering.refuse(
            "ManaColor",
            color,
            NodeCapability::Engine("a chosen color in this place"),
        ));
    }
    Ok(fixed_color(color).filter(|kind| *kind != ManaColor::Colorless))
}

/// A fixed mana symbol, including colorless. A chosen color requires a binding.
pub(crate) fn fixed_color(color: &ir::ManaColor) -> Option<ManaColor> {
    Some(match color {
        ir::ManaColor::White => ManaColor::White,
        ir::ManaColor::Blue => ManaColor::Blue,
        ir::ManaColor::Black => ManaColor::Black,
        ir::ManaColor::Red => ManaColor::Red,
        ir::ManaColor::Green => ManaColor::Green,
        ir::ManaColor::Colorless => ManaColor::Colorless,
        ir::ManaColor::Chosen => return None,
    })
}

/// A nonempty union of fixed color words, in catalog order (CR 105.2).
pub(super) fn color_alternatives(filters: &[ir::ObjectFilter]) -> Option<Vec<ManaColor>> {
    let mut set = vizier_content_magic::ColorSet::default();
    for filter in filters {
        let ir::ObjectFilter::Color(color) = filter else {
            return None;
        };
        let color = fixed_color(color).filter(|color| *color != ManaColor::Colorless)?;
        set.insert(color);
    }
    (set.bits() != 0).then(|| {
        ManaColor::ALL
            .into_iter()
            .filter(|color| set.contains(*color))
            .gather()
    })
}

/// The registered name of a creature type. Oracle encodes a type by its
/// printed words without spaces or hyphens.
pub(crate) fn creature_type_name(kind: &SubType) -> Option<&'static str> {
    registered_creature_type(serde_json::to_value(kind).ok()?.as_str()?)
        .or_else(|| card_subtype_name(kind, PrintedOn::Creature))
}

/// What has a subtype that the rules snapshot does not list.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PrintedOn {
    Creature,
    Other,
}

/// A subtype that the rules snapshot does not list and that a card prints
/// (rule 205.3): playtest and newer cards name their own. It is not one of
/// the creature types that a choice of a creature type offers.
fn card_subtype_name(kind: &SubType, printed_on: PrintedOn) -> Option<&'static str> {
    let (on, name) = if matches!(kind, SubType::Pigeon) {
        // New Coopenna.
        (PrintedOn::Creature, "Pigeon")
    } else if matches!(kind, SubType::MindlessOne) {
        // Rise from the Nether.
        (PrintedOn::Creature, "Mindless-One")
    } else if matches!(kind, SubType::Note) {
        // Saheeli, Poet's Muse and Huatli, Inventor's Inspiration.
        (PrintedOn::Other, "Note")
    } else if matches!(kind, SubType::Rondvaartboot) {
        // Grachtengordel.
        (PrintedOn::Other, "Rondvaartboot")
    } else if matches!(kind, SubType::Dimension) {
        // Temple of Khonshu.
        (PrintedOn::Other, "Dimension")
    } else {
        return None;
    };
    (on == printed_on).then_some(name)
}

pub(crate) fn land_type(value: &LandType) -> Option<BasicLandType> {
    match value {
        LandType::Plains => Some(BasicLandType::Plains),
        LandType::Island => Some(BasicLandType::Island),
        LandType::Swamp => Some(BasicLandType::Swamp),
        LandType::Mountain => Some(BasicLandType::Mountain),
        LandType::Forest => Some(BasicLandType::Forest),
        LandType::Cave
        | LandType::Desert
        | LandType::Gate
        | LandType::Lair
        | LandType::Locus
        | LandType::Mine
        | LandType::Planet
        | LandType::PowerPlant
        | LandType::Sphere
        | LandType::Tower
        | LandType::Town
        | LandType::Urzas => None,
    }
}

/// The name of a basic land type, which a permanent has as a subtype
/// (rule 205.3i).
pub(crate) fn basic_land_type_name(kind: &SubType) -> Option<&'static str> {
    let value = serde_json::to_value(kind).ok()?;
    ["Plains", "Island", "Swamp", "Mountain", "Forest"]
        .into_iter()
        .find(|name| value.as_str() == Some(name))
}

/// A land subtype named by an Oracle subtype value (rule 205.3i).
pub(crate) fn land_subtype_name(kind: &SubType) -> Option<&'static str> {
    if matches!(kind, SubType::Cave) {
        Some("Cave")
    } else if matches!(kind, SubType::Desert) {
        Some("Desert")
    } else if matches!(kind, SubType::Gate) {
        Some("Gate")
    } else if matches!(kind, SubType::Lair) {
        Some("Lair")
    } else if matches!(kind, SubType::Locus) {
        Some("Locus")
    } else if matches!(kind, SubType::Mine) {
        Some("Mine")
    } else if matches!(kind, SubType::Planet) {
        Some("Planet")
    } else if matches!(kind, SubType::PowerPlant) {
        Some("Power-Plant")
    } else if matches!(kind, SubType::Sphere) {
        Some("Sphere")
    } else if matches!(kind, SubType::Tower) {
        Some("Tower")
    } else if matches!(kind, SubType::Town) {
        Some("Town")
    } else if matches!(kind, SubType::Urzas) {
        Some("Urza's")
    } else {
        basic_land_type_name(kind)
    }
}

/// Permanent selection and spell observation can name subtypes from
/// several domains (CR 205.3g–j, m). Keep these out of creature-only choices.
pub(super) fn permanent_subtype_name(kind: &SubType) -> Option<&'static str> {
    macro_rules! single_word_subtypes {
        ($($name:ident),+ $(,)?) => {
            $(if let SubType::$name = kind {
                return Some(stringify!($name));
            })+
        };
    }
    if let Some(name) = card_subtype_name(kind, PrintedOn::Other) {
        return Some(name);
    }
    single_word_subtypes!(
        // Artifact
        Attraction,
        Blood,
        Bobblehead,
        Book,
        Clue,
        Communicator,
        Equipment,
        Food,
        Fortification,
        Gold,
        Heartwood,
        Incubator,
        Infinity,
        Junk,
        Lander,
        Map,
        Mutagen,
        Powerstone,
        Spacecraft,
        Stone,
        Treasure,
        Vehicle,
        Vibranium,
        // Enchantment
        Aura,
        Background,
        Cartouche,
        Case,
        Class,
        Curse,
        Plan,
        Role,
        Room,
        Rune,
        Saga,
        Shard,
        Shrine,
    );
    planeswalker_subtype_name(kind)
        .or_else(|| creature_type_name(kind))
        .or_else(|| land_subtype_name(kind))
}

/// The planeswalker types (rule 205.3j).
pub(super) fn planeswalker_subtype_name(kind: &SubType) -> Option<&'static str> {
    macro_rules! planeswalker_types {
        ($($name:ident),+ $(,)?) => {
            $(if let SubType::$name = kind {
                return Some(stringify!($name));
            })+
        };
    }
    planeswalker_types!(
        Ajani,
        Aminatou,
        Angrath,
        Arlinn,
        Ashiok,
        Bahamut,
        Basri,
        Bolas,
        Calix,
        Chandra,
        Comet,
        Dack,
        Dakkon,
        Daretti,
        Davriel,
        Dellian,
        Dihada,
        Domri,
        Dovin,
        Ellywick,
        Elminster,
        Elspeth,
        Estrid,
        Freyalise,
        Garruk,
        Gideon,
        Grist,
        Guff,
        Huatli,
        Jace,
        Jared,
        Jaya,
        Jeska,
        Kaito,
        Karn,
        Kasmina,
        Kaya,
        Kiora,
        Koth,
        Liliana,
        Lolth,
        Lukka,
        Minsc,
        Mordenkainen,
        Nahiri,
        Narset,
        Niko,
        Nissa,
        Nixilis,
        Oko,
        Quintorius,
        Ral,
        Rowan,
        Saheeli,
        Samut,
        Sarkhan,
        Serra,
        Sivitri,
        Sorin,
        Szat,
        Tamiyo,
        Tasha,
        Teferi,
        Teyo,
        Tezzeret,
        Tibalt,
        Tyvar,
        Ugin,
        Urza,
        Venser,
        Vivien,
        Vraska,
        Vronos,
        Will,
        Windgrace,
        Wrenn,
        Xenagos,
        Yanggu,
        Yanling,
        Zariel,
    );
    None
}

/// Instants and sorceries have their own subtypes (205.3k). A spell can
/// also have a creature type or another permanent subtype.
pub(super) fn spell_subtype_name(kind: &SubType) -> Option<&'static str> {
    if matches!(kind, SubType::Adventure) {
        Some("Adventure")
    } else if matches!(kind, SubType::Arcane) {
        Some("Arcane")
    } else if matches!(kind, SubType::Lesson) {
        Some("Lesson")
    } else if matches!(kind, SubType::Omen) {
        Some("Omen")
    } else if matches!(kind, SubType::Trap) {
        Some("Trap")
    } else {
        permanent_subtype_name(kind)
    }
}

/// A typed creature subtype in a domain-specific replacement.
pub(super) fn registered_creature_name(
    kind: &oracle_ir_grammar::model::mtg_types::CreatureType,
) -> Option<&'static str> {
    registered_creature_type(serde_json::to_value(kind).ok()?.as_str()?)
}

/// The registered name of a creature type the grammar names by its
/// identifier, such as "Assembly-Worker" for `AssemblyWorker`.
pub(crate) fn registered_creature_type(identifier: &str) -> Option<&'static str> {
    let label = match identifier {
        "AssemblyWorker" => "Assembly-Worker",
        "Ctan" => "C'tan",
        "ElAurian" => "El-Aurian",
        "JemHadar" => "Jem'Hadar",
        "NaKuhl" => "Na'kuhl",
        "Shiar" => "Shi'ar",
        "TimeLord" => "Time Lord",
        "VauNAkat" => "Vau-N'Akat",
        name => name,
    };
    vizier_content_magic::CREATURE_SUBTYPES
        .lines()
        .find(|registered| *registered == label)
}

/// A creature type by its registered name.
pub fn creature_type(lowering: &mut Lowering, kind: &SubType) -> Lowered<&'static str> {
    creature_type_name(kind).ok_or_else(|| lowering.refuse("SubType", kind, unnamed_subtype(kind)))
}

/// Why a subtype has no name here: its card type is wrong for the reader,
/// or the rules list no such subtype (rule 205.3).
pub(super) fn unnamed_subtype(kind: &SubType) -> NodeCapability {
    NodeCapability::Engine(if spell_subtype_name(kind).is_some() {
        "a subtype of another card type in this place"
    } else {
        "subtype name that the rules snapshot does not list"
    })
}

/// The permanent type of a card type. Other card types are not permanents.
pub fn permanent_type(card_type: &CardType) -> Option<crate::PermanentType> {
    match card_type {
        CardType::Artifact => Some(crate::PermanentType::Artifact),
        CardType::Creature => Some(crate::PermanentType::Creature),
        CardType::Enchantment => Some(crate::PermanentType::Enchantment),
        CardType::Land => Some(crate::PermanentType::Land),
        CardType::Planeswalker => Some(crate::PermanentType::Planeswalker),
        CardType::Battle
        | CardType::Conspiracy
        | CardType::Dungeon
        | CardType::Instant
        | CardType::Kindred
        | CardType::Phenomenon
        | CardType::Plane
        | CardType::Scheme
        | CardType::Sorcery
        | CardType::Vanguard
        | CardType::Rank => None,
    }
}

/// The name a zone card predicate gives a card type: a permanent type, or
/// instant, sorcery or battle.
pub fn zone_card_type_name(card_type: &CardType) -> Option<String> {
    match card_type {
        CardType::Instant => Some("Instant".to_owned()),
        CardType::Sorcery => Some("Sorcery".to_owned()),
        CardType::Battle => Some("Battle".to_owned()),
        CardType::Artifact
        | CardType::Creature
        | CardType::Enchantment
        | CardType::Land
        | CardType::Planeswalker
        | CardType::Conspiracy
        | CardType::Dungeon
        | CardType::Kindred
        | CardType::Phenomenon
        | CardType::Plane
        | CardType::Scheme
        | CardType::Vanguard
        | CardType::Rank => {
            permanent_type(card_type).map(|permanent_type| permanent_type.oracle_name().to_owned())
        }
    }
}

/// A card type or nonempty union of card types using the runtime bits.
pub(super) fn type_mask(filter: &ir::ObjectFilter) -> Option<u8> {
    if let ir::ObjectFilter::CardType(kind) = filter {
        Some(card_type(kind)?.runtime_bit())
    } else if let ir::ObjectFilter::AnyOf(filters) = filter
        && !filters.is_empty()
    {
        filters
            .iter()
            .try_fold(0, |mask, filter| Some(mask | type_mask(filter)?))
    } else {
        None
    }
}

/// The engine card type of an Oracle card type, for the predicate's type
/// atom. Other card types have no runtime bit.
pub fn card_type(card_type: &CardType) -> Option<vizier_content_magic::RegionCardType> {
    use vizier_content_magic::RegionCardType;
    match card_type {
        CardType::Battle => Some(RegionCardType::Battle),
        CardType::Instant => Some(RegionCardType::Instant),
        CardType::Sorcery => Some(RegionCardType::Sorcery),
        CardType::Artifact
        | CardType::Creature
        | CardType::Enchantment
        | CardType::Land
        | CardType::Planeswalker
        | CardType::Conspiracy
        | CardType::Dungeon
        | CardType::Kindred
        | CardType::Phenomenon
        | CardType::Plane
        | CardType::Scheme
        | CardType::Vanguard
        | CardType::Rank => permanent_type(card_type).map(RegionCardType::Permanent),
    }
}

/// The engine supertype of an Oracle supertype.
pub fn supertype(supertype: &SuperType) -> vizier_content_magic::Supertype {
    use vizier_content_magic::Supertype;
    match supertype {
        SuperType::Basic => Supertype::Basic,
        SuperType::Legendary => Supertype::Legendary,
        SuperType::Ongoing => Supertype::Ongoing,
        SuperType::Snow => Supertype::Snow,
        SuperType::World => Supertype::World,
    }
}

/// The name of a supertype a token definition can print.
pub fn token_supertype(lowering: &mut Lowering, supertype: &SuperType) -> Lowered<&'static str> {
    match supertype {
        SuperType::Legendary => Ok("Legendary"),
        SuperType::Snow => Ok("Snow"),
        SuperType::Basic | SuperType::Ongoing | SuperType::World => Err(lowering.refuse(
            "SuperType",
            supertype,
            NodeCapability::Engine("token with this supertype"),
        )),
    }
}

/// A generic mana symbol encoded by the grammar's typed term vocabulary.
pub(crate) fn generic_mana_operand(operand: &ir::Operand) -> Option<u32> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = operand
    else {
        return None;
    };
    let [ir::Operand::Integer(amount)] = operands.as_slice() else {
        return None;
    };
    (family == "ManaSymbol" && form == "ManaCostGeneric").then_some(())?;
    u32::try_from(*amount).ok()
}

pub(crate) fn legendary_bands(granted: &ir::Ability) -> bool {
    use ir::ObjectFilter::{AllOf, CardType as Type, Supertype};
    use oracle_ir_grammar::model::mtg_types::{CardType, SuperType};
    let ir::Ability::Mechanic {
        mechanic: ir::Mechanic::BandsWithOthers,
        cost: None,
        amount: None,
        filter: Some(AllOf(filters)),
    } = granted
    else {
        return false;
    };
    matches!(
        filters.as_slice(),
        [Type(CardType::Creature), Supertype(SuperType::Legendary)]
            | [Supertype(SuperType::Legendary), Type(CardType::Creature)]
    )
}

/// A bands-with-others filter relative to the ability's own source.
pub(crate) fn same_name_bands(lowering: &Lowering, granted: &ir::Ability) -> bool {
    use ir::ObjectFilter::{AllOf, CardType as Type, SharesNameWith};
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::Ability::Mechanic {
        mechanic: ir::Mechanic::BandsWithOthers,
        cost: None,
        amount: None,
        filter: Some(AllOf(filters)),
    } = granted
    else {
        return false;
    };
    let ([Type(CardType::Creature), name] | [name, Type(CardType::Creature)]) = filters.as_slice()
    else {
        return false;
    };
    // As with a token's own named grant, bind a literal operand only
    // to the face that printed this self grant. A granted copy cannot
    // borrow the printed name of the granting permanent.
    matches!(name, SharesNameWith(ir::ObjectRef::Source))
        || matches!(name, ir::ObjectFilter::Name(n)
            if lowering.origin == super::context::AbilityOrigin::Printed
                && lowering.source_creature
                && !n.is_empty()
                && lowering.printed_face.as_ref().is_some_and(|face| face.name == *n))
}

pub(crate) fn controlled_creatures(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter::{AllOf, CardType as Type, ControlledBy};
    let controller = |players: &ir::PlayerSet| {
        matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
    };
    matches!(filter, AllOf(filters) if matches!(filters.as_slice(), [Type(CardType::Creature), ControlledBy(players)]
        | [ControlledBy(players), Type(CardType::Creature)] if controller(players)))
}

/// The expansions encoded in the deployed original-printing predicate.
pub(super) fn original_expansion(filter: &ir::ObjectFilter) -> Option<crate::ExpansionCode> {
    let ir::ObjectFilter::NameFirstPrintedIn(printing) = filter else {
        return None;
    };
    crate::ExpansionCode::from_oracle_name(match printing {
        ir::FirstPrinting::ArabianNights => "Arabian Nights",
        ir::FirstPrinting::Antiquities => "Antiquities",
        ir::FirstPrinting::Homelands => return None,
    })
}

/// One card type or subtype, or the union of those alternatives, as champion
/// and a sacrifice cost name them.
pub(super) fn type_or_subtype_union(
    filter: &ir::ObjectFilter,
) -> Option<crate::TargetSpecPredicate> {
    let alternatives = if let ir::ObjectFilter::AnyOf(filters) = filter {
        filters.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let mut card_types = Vec::new();
    let mut subtypes = Vec::new();
    for qualifier in alternatives {
        if let ir::ObjectFilter::CardType(kind) = qualifier {
            card_types.push(permanent_type(kind)?);
        } else if let ir::ObjectFilter::Subtype(subtype) = qualifier {
            subtypes.push(permanent_subtype_name(subtype)?.to_owned());
        } else {
            return None;
        }
    }
    match (card_types.is_empty(), subtypes.is_empty()) {
        (true, true) => None,
        (true, false) => Some(crate::TargetSpecPredicate::PermanentSubtypes(subtypes)),
        (false, true) => Some(crate::TargetSpecPredicate::PermanentTypes(card_types)),
        (false, false) => Some(crate::TargetSpecPredicate::PermanentTypesOrSubtypes {
            card_types,
            subtypes,
        }),
    }
}

/// Whether a granted ability is umbra armor with no operand (rule 702.89).
pub(super) fn umbra_armor(granted: &ir::Ability) -> bool {
    let mut ability = granted;
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    matches!(
        ability,
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::UmbraArmor,
            cost: None,
            amount: None,
            filter: None,
        }
    )
}

#[cfg(test)]
mod vocabulary_tests {
    use super::*;

    #[test]
    fn named_counter_markers_keep_their_identity() {
        use CounterName::{
            DecayedCounter, DefenseCounter, DontCounter, ExaltedCounter, FinalityCounter,
            HoneCounter, QuestCounter, RadCounter, SamuraiCounter, ShieldCounter,
        };
        let resolve = |name| resolved_counter(&OracleCounter::Named(name));
        assert_eq!(resolve(QuestCounter), Some(CounterKind::Quest));
        assert_eq!(resolve(DontCounter).unwrap().source_name(), "don't");
        assert_eq!(
            resolve(CounterName::Custom("Quest".into())),
            Some(CounterKind::Quest)
        );
        assert_eq!(resolve(ShieldCounter), Some(CounterKind::Shield));
        assert_eq!(resolve(FinalityCounter), Some(CounterKind::Finality));
        assert_eq!(resolve(RadCounter), Some(CounterKind::Rad));
        assert_eq!(resolve(DefenseCounter), Some(CounterKind::Defense));
        assert_eq!(resolve(ExaltedCounter), Some(CounterKind::Exalted));
        assert_eq!(resolve(DecayedCounter), None);
        assert_eq!(resolve(HoneCounter), Some(CounterKind::Hone));
        assert_eq!(
            resolve(CounterName::TrainingCounter),
            Some(CounterKind::Training)
        );
        assert_eq!(resolve(SamuraiCounter), None);
    }

    #[test]
    fn pinned_artifact_and_spell_subtypes_keep_their_domains() {
        for (kind, expected) in [
            (SubType::Bobblehead, "Bobblehead"),
            (SubType::Blood, "Blood"),
            (SubType::Heartwood, "Heartwood"),
            (SubType::Case, "Case"),
            (SubType::Chandra, "Chandra"),
            (SubType::Planet, "Planet"),
        ] {
            assert_eq!(permanent_subtype_name(&kind), Some(expected));
            assert_eq!(creature_type_name(&kind), None);
        }
        assert_eq!(spell_subtype_name(&SubType::Lesson), Some("Lesson"));
        assert_eq!(permanent_subtype_name(&SubType::Lesson), None);
        assert_eq!(creature_type_name(&SubType::Lesson), None);
    }
}
