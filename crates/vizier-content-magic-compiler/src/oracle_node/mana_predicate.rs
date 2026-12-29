//! A spending restriction (CR 106.6): the printed tree of "either", "and" and
//! "not" as literals in disjunctive normal form, and the riders that the mana
//! puts on the spell it pays for.
use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;

use crate::oracle_node::values::object_property;
use crate::oracle_node::vocabulary;
use crate::{
    MAXIMUM_MANA_SPEND_RESTRICTIONS, MAXIMUM_MANA_SPEND_RIDERS, MAXIMUM_MANA_SPEND_VALUE,
    ManaColor, ManaPayments, ManaRiderEffect, ManaRiderSpell, ManaSpendAlternative, ManaSpendAtom,
    ManaSpendFact as Fact, ManaSpendLiteral, ManaSpendPredicateSpec,
    ManaSpendQualitySpec as Quality, ManaSpendRestrictionSpec as Restriction, ManaSpendRider,
    ManaSpendSubjectFact as Subject, PermanentType, RegionCardType, mana_spend_terms,
};

type Atom = ManaSpendAtom<Quality>;
type Rider = ManaSpendRider<Quality, RegionCardType>;
type Literal = ManaSpendLiteral<Quality>;
/// The payments and the literals of one alternative.
type Group = ManaSpendAlternative<Quality>;

/// One conjunction of literals.
type Conjunction = Vec<Literal>;

/// A restriction carried by each unit produced by one mana ability.
pub(crate) fn spend_restriction(restriction: &ir::ManaUse) -> Option<Restriction> {
    use ir::ManaUse;
    // This limits the cost that a unit pays and not the payment, so no term
    // can say it.
    if let ManaUse::Not(excluded) = restriction
        && matches!(
            excluded.as_ref(),
            ManaUse::Purpose(ir::ManaPurpose::GenericCost)
        )
    {
        return Some(Restriction::NotForGenericCosts);
    }
    let (groups, riders) = if let ManaUse::All(parts) = restriction {
        let [first, second] = parts.as_slice() else {
            return None;
        };
        let (limit, gift) = if is_gift(second) {
            (first, second)
        } else {
            (second, first)
        };
        (uses(limit)?, gifts(gift)?)
    } else if is_gift(restriction) {
        (Vec::new(), gifts(restriction)?)
    } else {
        (uses(restriction)?, Vec::new())
    };
    build(groups, riders)
}

/// The restriction of mana whose ability waits for the spell that it pays
/// for. It limits no spending, and every payment carries the rider.
pub(crate) fn spend_trigger() -> Option<Restriction> {
    let rider = Rider {
        effect: ManaRiderEffect::TriggersAbility,
        spell: None,
    };
    build(Vec::new(), vec![rider])
}

/// The engine part that a restriction without an exact term or rider needs.
/// It names the first part of the printed tree that does not lower.
pub(crate) fn restriction_gap(restriction: &ir::ManaUse) -> &'static str {
    use ir::{ManaPurpose as Purpose, ManaUse};
    let part = |parts: &[ManaUse]| {
        parts
            .iter()
            .find(|part| spend_restriction(part).is_none())
            .map(restriction_gap)
    };
    match restriction {
        ManaUse::CastSpell(_) | ManaUse::Not(_) => "a spell quality that payment does not record",
        ManaUse::ActivateAbility { .. } => "a source quality that payment does not record",
        ManaUse::ActivateMatchingAbility(_) => "an ability quality that payment does not record",
        ManaUse::Either(parts) => {
            part(parts).unwrap_or("more alternatives than one unit of mana holds")
        }
        ManaUse::All(parts) => {
            part(parts).unwrap_or("a restriction joined with a second restriction")
        }
        ManaUse::Purpose(Purpose::XCost | Purpose::CostContaining(_)) => {
            "costs that contain this printed symbol"
        }
        ManaUse::Purpose(
            Purpose::CumulativeUpkeep
            | Purpose::UnlockDoor
            | Purpose::TurnFaceUp(_)
            | Purpose::MorphCost
            | Purpose::DisturbCost
            | Purpose::Foretell
            | Purpose::GenericCost
            | Purpose::ClassLevel
            | Purpose::AbilityKeyword(_),
        ) => "a cost kind that payment does not record",
        ManaUse::Persists(_) => "restricted mana that stays past its step",
        ManaUse::SpentOn { .. } => "a change to the spell from spent mana",
        ManaUse::WhenSpent { .. } => "an ability that spending mana triggers",
        ManaUse::SpentGives { .. } => "a spell effect from spent mana",
        ManaUse::Primitive { .. } => "a rules-defined mana use",
    }
}

fn literal(atom: Atom) -> Literal {
    Literal {
        atom,
        negated: false,
    }
}

fn subject(fact: Subject) -> Literal {
    literal(Atom::Subject(fact))
}

fn uses(restriction: &ir::ManaUse) -> Option<Vec<Group>> {
    use ir::ManaUse;
    match restriction {
        ManaUse::CastSpell(filter) => grouped(ManaPayments::CAST, filter),
        ManaUse::ActivateAbility {
            sources,
            permanents_only,
        } => grouped(
            if *permanents_only {
                ManaPayments::ACTIVATE_PERMANENT
            } else {
                ManaPayments::ACTIVATE
            },
            sources,
        ),
        ManaUse::Either(options) => {
            if options.is_empty() || options.len() > MAXIMUM_MANA_SPEND_RESTRICTIONS {
                return None;
            }
            let mut groups = Vec::new();
            for option in options {
                groups.extend(uses(option)?);
            }
            Some(groups)
        }
        ManaUse::Not(excluded) => outside(excluded),
        ManaUse::Purpose(purpose) => purposes(purpose),
        ManaUse::All(_)
        | ManaUse::Primitive { .. }
        | ManaUse::Persists(_)
        | ManaUse::SpentOn { .. }
        | ManaUse::WhenSpent { .. }
        | ManaUse::SpentGives { .. }
        | ManaUse::ActivateMatchingAbility(_) => None,
    }
}

fn grouped(payments: u8, filter: &ir::ObjectFilter) -> Option<Vec<Group>> {
    conjunctions(filter)?
        .into_iter()
        .map(|literals| {
            let admitted = literals.iter().all(|literal| admits(payments, *literal));
            admitted.then_some(Group { payments, literals })
        })
        .gather()
}

/// "Can't be spent to cast X spells": every payment that casts no spell, or a
/// spell that lacks X.
fn outside(excluded: &ir::ManaUse) -> Option<Vec<Group>> {
    let ir::ManaUse::CastSpell(filter) = excluded else {
        return None;
    };
    let casts_nothing = Group {
        payments: ManaPayments::NOT_CAST,
        literals: Vec::new(),
    };
    if matches!(filter, ir::ObjectFilter::Any) {
        return Some(vec![casts_nothing]);
    }
    let excluded = negation(filter)?;
    if !admits(ManaPayments::CAST, excluded) {
        return None;
    }
    Some(vec![
        casts_nothing,
        Group {
            payments: ManaPayments::CAST,
            literals: vec![excluded],
        },
    ])
}

/// The one literal that says a filter does not hold.
fn negation(filter: &ir::ObjectFilter) -> Option<Literal> {
    let found = conjunctions(filter)?;
    let [only] = found.as_slice() else {
        return None;
    };
    let [literal] = only.as_slice() else {
        return None;
    };
    // With no chosen type the atom is false, so its negation would be true. A
    // spell is offered before its X is chosen, so an upper bound is not exact.
    if matches!(
        literal.atom,
        Atom::Quality(Quality::Fact(
            Fact::ChosenCreatureType | Fact::ManaValueAtLeast(_)
        ))
    ) {
        return None;
    }
    Some(Literal {
        atom: literal.atom,
        negated: !literal.negated,
    })
}

/// Whether every payment of the group can answer the literal.
fn admits(payments: u8, literal: Literal) -> bool {
    let described = ManaPayments::CAST | ManaPayments::ACTIVATE | ManaPayments::TURN_FACE_UP;
    match literal.atom {
        Atom::Subject(fact) => payments & !fact.payments() == 0,
        Atom::Quality(quality) => match quality {
            Quality::Any => true,
            // A spell fact says nothing of the source of an ability.
            Quality::Fact(
                Fact::ManaValueAtLeast(_)
                | Fact::ExactColorCount(_)
                | Fact::VariableCost
                | Fact::NoAbilities
                | Fact::Commander,
            ) => payments == ManaPayments::CAST,
            Quality::Fact(Fact::ChosenCreatureType)
            | Quality::CardType(_)
            | Quality::Subtype(_)
            | Quality::Supertype(_)
            | Quality::Color(_)
            | Quality::Colorless
            | Quality::Multicolored => payments & !described == 0,
        },
    }
}

/// A purpose that is no spell filter. A mechanic whose costs the engine does
/// not tell apart refuses.
fn purposes(purpose: &ir::ManaPurpose) -> Option<Vec<Group>> {
    use ir::ManaPurpose as Purpose;
    let group = |payments, literals| Some(vec![Group { payments, literals }]);
    match purpose {
        Purpose::CumulativeUpkeep => group(ManaPayments::CUMULATIVE_UPKEEP, Vec::new()),
        Purpose::UnlockDoor => group(ManaPayments::UNLOCK_DOOR, Vec::new()),
        Purpose::TurnFaceUp(filter) => grouped(ManaPayments::TURN_FACE_UP, filter),
        Purpose::MorphCost => group(
            ManaPayments::TURN_FACE_UP,
            vec![subject(Subject::MorphCost)],
        ),
        Purpose::DisturbCost => group(ManaPayments::CAST, vec![subject(Subject::Disturb)]),
        Purpose::Foretell => group(ManaPayments::FORETELL, Vec::new()),
        Purpose::AbilityKeyword(ir::AbilityKeyword::PowerUp) => {
            group(ManaPayments::ACTIVATE, vec![subject(Subject::PowerUp)])
        }
        Purpose::AbilityKeyword(ir::AbilityKeyword::Equip) => {
            group(ManaPayments::ACTIVATE, vec![subject(Subject::Equip)])
        }
        Purpose::XCost => group(ManaPayments::ALL, vec![subject(Subject::CostHasX)]),
        Purpose::CostContaining(symbol) => is_colorless_symbol(symbol)
            .then(|| group(ManaPayments::ALL, vec![subject(Subject::CostHasColorless)]))
            .flatten(),
        Purpose::GenericCost | Purpose::ClassLevel | Purpose::AbilityKeyword(_) => None,
    }
}

/// The mana symbol {C}.
fn is_colorless_symbol(symbol: &ir::Operand) -> bool {
    matches!(symbol, ir::Operand::Term { family, form, operands }
        if family == "ManaSymbol" && form == "ManaCostC" && operands.is_empty())
}

/// The filter in disjunctive normal form, at most one entry per restriction.
fn conjunctions(filter: &ir::ObjectFilter) -> Option<Vec<Conjunction>> {
    use ir::ObjectFilter as F;
    let bounded = |length: usize| (1..=MAXIMUM_MANA_SPEND_RESTRICTIONS).contains(&length);
    if vocabulary::own_commander(filter) {
        // The commander of the player who pays is one quality.
        Some(vec![vec![literal(Atom::Quality(Quality::Fact(
            Fact::Commander,
        )))]])
    } else if let F::Any = filter {
        Some(vec![Vec::new()])
    } else if let F::AllOf(parts) = filter {
        if !bounded(parts.len()) {
            return None;
        }
        let mut found = vec![Vec::new()];
        for part in parts {
            let next = conjunctions(part)?;
            if !bounded(found.len().checked_mul(next.len())?) {
                return None;
            }
            found = found
                .iter()
                .flat_map(|left| next.iter().map(move |right| joined(left, right)))
                .gather();
        }
        Some(found)
    } else if let F::AnyOf(parts) = filter {
        if !bounded(parts.len()) {
            return None;
        }
        let mut found = Vec::<Conjunction>::new();
        for part in parts {
            for next in conjunctions(part)? {
                // A repeated alternative is not a printed shape.
                if found.contains(&next) {
                    return None;
                }
                found.push(next);
            }
        }
        bounded(found.len()).then_some(found)
    } else if let F::Not(inner) = filter {
        Some(vec![vec![negation(inner)?]])
    } else {
        Some(vec![literals(filter)?])
    }
}

fn joined(left: &[Literal], right: &[Literal]) -> Conjunction {
    let mut all = left.to_vec();
    for literal in right {
        if !all.contains(literal) {
            all.push(*literal);
        }
    }
    all
}

/// The literals of one leaf of the filter.
fn literals(filter: &ir::ObjectFilter) -> Option<Conjunction> {
    use ir::ObjectFilter as F;
    let one = |literal| Some(vec![literal]);
    let not = |quality| Literal {
        atom: Atom::Quality(quality),
        negated: true,
    };
    if let F::Cast {
        by: None,
        from: Some(scope),
    } = filter
    {
        cast_origin(scope)
    } else if matches!(filter, F::HasKeywordFamily(ir::KeywordFamily::Flashback)) {
        one(subject(Subject::Flashback))
    } else if matches!(filter, F::HasKeywordFamily(ir::KeywordFamily::Freerunning)) {
        one(subject(Subject::Freerunning))
    } else if matches!(filter, F::State(ir::ObjectState::Kicked)) {
        one(subject(Subject::Kicked))
    } else if matches!(filter, F::HasKeyword(ir::Keyword::Devoid)) {
        one(subject(Subject::Devoid))
    } else if matches!(filter, F::State(ir::ObjectState::FaceDown)) {
        one(subject(Subject::FaceDown))
    } else if matches!(filter, F::State(ir::ObjectState::Manifested)) {
        one(subject(Subject::Manifested))
    } else if matches!(
        filter,
        F::OwnedBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    ) {
        one(subject(Subject::Owned))
    } else if matches!(
        filter,
        F::OwnedBy(ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController))
    ) {
        one(Literal {
            atom: Atom::Subject(Subject::Owned),
            negated: true,
        })
    } else if matches!(
        filter,
        F::Property {
            property: ir::Property::ColorCount,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::Greater,
                value: ir::Expr::Constant(0)
            } | ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1)
            }
        }
    ) {
        // "One or more colors".
        one(not(Quality::Colorless))
    } else {
        match quality(filter)? {
            Quality::Any => None,
            quality @ (Quality::CardType(_)
            | Quality::Subtype(_)
            | Quality::Supertype(_)
            | Quality::Color(_)
            | Quality::Colorless
            | Quality::Multicolored
            | Quality::Fact(
                Fact::ManaValueAtLeast(_)
                | Fact::ExactColorCount(_)
                | Fact::VariableCost
                | Fact::NoAbilities
                | Fact::Commander
                | Fact::ChosenCreatureType,
            )) => one(literal(Atom::Quality(quality))),
        }
    }
}

/// Where a spell is cast from (CR 601.2a). "Your" zone is the zone of the
/// player who spends the mana, and a graveyard holds its owner's cards.
fn cast_origin(scope: &ir::ZoneScope) -> Option<Conjunction> {
    use ir::{EventZone as Zone, PlayerSet, ZoneScope};
    match scope {
        ZoneScope::Shared(Zone::Exile) => Some(vec![subject(Subject::CastFromExile)]),
        ZoneScope::Players {
            zone: Zone::Graveyard,
            players: PlayerSet::All,
        } => Some(vec![subject(Subject::CastFromGraveyard)]),
        ZoneScope::Players {
            zone: Zone::Graveyard,
            players,
        } if spender(players) => Some(vec![
            subject(Subject::CastFromGraveyard),
            subject(Subject::Owned),
        ]),
        ZoneScope::Players {
            zone: Zone::Hand,
            players,
        } if spender(players) => Some(vec![subject(Subject::CastFromHand)]),
        ZoneScope::Shared(_) | ZoneScope::Players { .. } => None,
    }
}

fn spender(players: &ir::PlayerSet) -> bool {
    if matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        true
    } else if let ir::PlayerSet::One(ir::PlayerRef::CasterOf(object)) = players {
        matches!(object.as_ref(), ir::ObjectRef::Candidate)
    } else {
        false
    }
}

/// Whether the words state what the paid spell gets, and limit no spending.
fn is_gift(restriction: &ir::ManaUse) -> bool {
    matches!(
        restriction,
        ir::ManaUse::SpentGives { .. } | ir::ManaUse::SpentOn { .. }
    )
}

/// "That spell can't be countered", "that creature enters with an additional
/// +1/+1 counter", and "it gains haste".
fn gifts(restriction: &ir::ManaUse) -> Option<Vec<Rider>> {
    let (spells, effect) = match restriction {
        ir::ManaUse::SpentGives { spells, effects } => {
            if let Some(rider) = commander_counters(spells, effects) {
                return Some(vec![rider]);
            }
            let [effect] = effects.as_slice() else {
                return None;
            };
            (spells, rider_effect(effect)?)
        }
        ir::ManaUse::SpentOn {
            spells,
            changes,
            until,
        } => (spells, haste(spells, changes, until)?),
        ir::ManaUse::CastSpell(_)
        | ir::ManaUse::ActivateAbility { .. }
        | ir::ManaUse::All(_)
        | ir::ManaUse::Either(_)
        | ir::ManaUse::Not(_)
        | ir::ManaUse::Primitive { .. }
        | ir::ManaUse::Persists(_)
        | ir::ManaUse::Purpose(_)
        | ir::ManaUse::WhenSpent { .. }
        | ir::ManaUse::ActivateMatchingAbility(_) => return None,
    };
    if matches!(spells, ir::ObjectFilter::Any) {
        return Some(vec![Rider {
            effect,
            spell: None,
        }]);
    }
    conjunctions(spells)?
        .into_iter()
        .map(|literals| {
            Some(Rider {
                effect,
                spell: Some(rider_spell(&literals)?),
            })
        })
        .gather()
}

/// "If you spend this mana to cast your commander, it enters with a number of
/// additional +1/+1 counters on it equal to the number of times it's been cast
/// from the command zone this game." The engine counts the casts of the paid
/// spell, so only this count of exactly these spells has a rider.
fn commander_counters(spells: &ir::ObjectFilter, effects: &[ir::Operand]) -> Option<Rider> {
    if !vocabulary::own_commander(spells) {
        return None;
    }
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
    let [ir::Operand::Number(count), counter] = operands.as_slice() else {
        return None;
    };
    let spell = object_property::command_casts_of(count)?;
    (family == "EnterFlag"
        && form == "EntersWithNumberCounters"
        && matches!(spell, ir::ObjectRef::Affected)
        && plus_one_counter(counter))
    .then_some(Rider {
        effect: ManaRiderEffect::CommanderCounterPerCast,
        spell: Some(ManaRiderSpell {
            negated: false,
            quality: Quality::Fact(Fact::Commander),
            card_type: None,
        }),
    })
}

fn plus_one_counter(operand: &ir::Operand) -> bool {
    matches!(
        operand,
        ir::Operand::Term {
            family,
            form,
            operands,
        } if family == "CounterType"
            && form == "PTCounter"
            && matches!(
                operands.as_slice(),
                [ir::Operand::Integer(1), ir::Operand::Integer(1)]
            )
    )
}

/// "If that mana is spent on a creature spell, it gains haste". Only a
/// permanent spell carries the haste to the battlefield, so the spells must be
/// creature spells.
fn haste(
    spells: &ir::ObjectFilter,
    changes: &[ir::Change],
    until: &ir::Duration,
) -> Option<ManaRiderEffect> {
    let creatures = conjunctions(spells)?.iter().all(|literals| {
        literals.iter().any(|literal| {
            !literal.negated
                && matches!(literal.atom, Atom::Quality(Quality::CardType(kind))
                    if kind == RegionCardType::Permanent(PermanentType::Creature))
        })
    });
    if !creatures || !matches!(changes, [ir::Change::GrantKeyword(ir::Keyword::Haste)]) {
        return None;
    }
    match until {
        ir::Duration::Indefinite => Some(ManaRiderEffect::GainsHaste),
        ir::Duration::EndOfTurn => Some(ManaRiderEffect::GainsHasteUntilEndOfTurn),
        ir::Duration::EndOfCombat
        | ir::Duration::UntilNextTurn(_)
        | ir::Duration::UntilEndOfNextTurn(_)
        | ir::Duration::WhileOnBattlefield(_)
        | ir::Duration::WhileControlled { .. }
        | ir::Duration::WhileMatches { .. }
        | ir::Duration::WhileExiled(_)
        | ir::Duration::UntilNext { .. }
        | ir::Duration::DuringNextUntapStep(_)
        | ir::Duration::DuringControllersNextUntapStep
        | ir::Duration::DuringNextTurn(_)
        | ir::Duration::Either(_)
        | ir::Duration::UntilPaid { .. }
        | ir::Duration::WhileAnyExiled(_)
        | ir::Duration::UntilCast(_)
        | ir::Duration::Primitive { .. }
        | ir::Duration::ExtraTurn(_)
        | ir::Duration::UntilEvent(_)
        | ir::Duration::While(_)
        | ir::Duration::WhileItMatches(_)
        | ir::Duration::ThroughNextTurn
        | ir::Duration::EndOfCombatOnNextTurn(_)
        | ir::Duration::UntilNextUntapStep(_)
        | ir::Duration::UntilLibraryTopChanges(_)
        | ir::Duration::ExtraCombat(_)
        | ir::Duration::WhilePlayerHasCounter { .. }
        | ir::Duration::UntilAnotherExiled { .. }
        | ir::Duration::DuringControllersNextUntapSteps(_)
        | ir::Duration::UntilStateBasedActionsChecked
        | ir::Duration::UntilEndOfNextUpkeep(_)
        | ir::Duration::WhileFaceUpPlane(_)
        | ir::Duration::WhileCastPermanentMatches { .. } => None,
    }
}

fn rider_effect(effect: &ir::Operand) -> Option<ManaRiderEffect> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = effect
    else {
        return None;
    };
    if family == "SpellEffect" && form == "CantBeCountered" && operands.is_empty() {
        return Some(ManaRiderEffect::CantBeCountered);
    }
    if family == "EnterFlag"
        && form == "EntersWithACounter"
        && let [counter] = operands.as_slice()
        && plus_one_counter(counter)
    {
        return Some(ManaRiderEffect::EntersWithPlusOneCounter);
    }
    None
}

/// One quality of the spell, optionally beside a card type.
fn rider_spell(literals: &[Literal]) -> Option<ManaRiderSpell<Quality, RegionCardType>> {
    let quality = |literal: &Literal| {
        if let Atom::Quality(quality) = literal.atom {
            // A rider does not read the creature type chosen for its source.
            // A rider has no alternative that admits a spell with {X}.
            (!matches!(
                quality,
                Quality::Fact(
                    Fact::ChosenCreatureType | Fact::ManaValueAtLeast(_) | Fact::ExactColorCount(_)
                )
            ) && admits(ManaPayments::CAST, *literal))
            .then_some(quality)
        } else {
            None
        }
    };
    let card_type = |literal: &Literal| {
        if !literal.negated
            && let Atom::Quality(Quality::CardType(kind)) = literal.atom
        {
            Some(kind)
        } else {
            None
        }
    };
    let (other, kind) = match literals {
        [only] => (only, None),
        [first, second] => {
            if let Some(kind) = card_type(second) {
                (first, Some(kind))
            } else {
                (second, Some(card_type(first)?))
            }
        }
        _ => return None,
    };
    Some(ManaRiderSpell {
        negated: other.negated,
        quality: quality(other)?,
        card_type: kind,
    })
}

fn build(mut groups: Vec<Group>, mut riders: Vec<Rider>) -> Option<Restriction> {
    for group in &mut groups {
        group.literals.sort_unstable();
    }
    let terms = mana_spend_terms(groups, Quality::Any)?;
    riders.sort_unstable();
    if (terms.is_empty() && riders.is_empty()) || riders.windows(2).any(|pair| pair[0] == pair[1]) {
        return None;
    }
    if terms.len() + riders.len() > MAXIMUM_MANA_SPEND_RESTRICTIONS
        || riders.len() > MAXIMUM_MANA_SPEND_RIDERS
    {
        return None;
    }
    let mut spec = ManaSpendPredicateSpec {
        terms: [None; MAXIMUM_MANA_SPEND_RESTRICTIONS],
        riders: [None; MAXIMUM_MANA_SPEND_RIDERS],
    };
    for (slot, term) in spec.terms.iter_mut().zip(terms) {
        *slot = Some(term);
    }
    for (slot, rider) in spec.riders.iter_mut().zip(riders) {
        *slot = Some(rider);
    }
    Some(Restriction::Predicate(spec))
}

/// A quality that is no printed type, color or supertype.
fn fact(filter: &ir::ObjectFilter) -> Option<Fact> {
    use ir::{Comparison, Expr, NumberTest, ObjectFilter, ObjectState, Property, ValueKind};
    if let ObjectFilter::Property {
        property: Property::ColorCount,
        test:
            NumberTest::Compare {
                comparison: Comparison::Equal,
                value: Expr::Constant(bound),
            },
    } = filter
    {
        u8::try_from(*bound)
            .ok()
            .filter(|bound| *bound <= 5)
            .map(Fact::ExactColorCount)
    } else if let ObjectFilter::Property {
        property: Property::ManaValue,
        test:
            NumberTest::Compare {
                comparison: Comparison::GreaterOrEqual,
                value: Expr::Constant(bound),
            },
    } = filter
    {
        u16::try_from(*bound)
            .ok()
            .filter(|bound| (1..=MAXIMUM_MANA_SPEND_VALUE).contains(bound))
            .map(Fact::ManaValueAtLeast)
    } else if matches!(filter, ObjectFilter::State(ObjectState::HasX)) {
        Some(Fact::VariableCost)
    } else if matches!(filter, ObjectFilter::State(ObjectState::NoAbilities)) {
        Some(Fact::NoAbilities)
    } else if matches!(filter, ObjectFilter::State(ObjectState::Commander)) {
        Some(Fact::Commander)
    } else if matches!(filter, ObjectFilter::Chosen(ValueKind::CreatureType)) {
        Some(Fact::ChosenCreatureType)
    } else {
        None
    }
}

fn quality(filter: &ir::ObjectFilter) -> Option<Quality> {
    use ir::{Comparison, Expr, NumberTest, ObjectFilter, Property};
    if let ObjectFilter::Any = filter {
        Some(Quality::Any)
    } else if let ObjectFilter::CardType(kind) = filter {
        Some(Quality::CardType(vocabulary::card_type(kind)?))
    } else if let ObjectFilter::Subtype(subtype) = filter {
        Some(Quality::Subtype(vocabulary::spell_subtype_name(subtype)?))
    } else if let ObjectFilter::Supertype(supertype) = filter {
        Some(Quality::Supertype(vocabulary::supertype(supertype)))
    } else if let ObjectFilter::Color(color) = filter {
        let color = vocabulary::fixed_color(color)?;
        Some(if color == ManaColor::Colorless {
            Quality::Colorless
        } else {
            Quality::Color(color)
        })
    } else if let ObjectFilter::Colorless = filter {
        Some(Quality::Colorless)
    } else if matches!(
        filter,
        ObjectFilter::Property {
            property: Property::ColorCount,
            test: NumberTest::Compare {
                comparison: Comparison::Greater,
                value: Expr::Constant(1)
            } | NumberTest::Compare {
                comparison: Comparison::GreaterOrEqual,
                value: Expr::Constant(2)
            }
        }
    ) {
        Some(Quality::Multicolored)
    } else {
        fact(filter).map(Quality::Fact)
    }
}
