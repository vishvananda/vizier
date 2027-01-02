//! Choice operands for repeated mana production.

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, IntegerComparison, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind,
    QueryKind, Register, ValueType,
};

use super::super::bindings::{Extent, Resolution};
use super::super::chosen::Choice;
use super::super::context::same_ir;
use super::super::filter;
use super::super::operation::apply;
use super::super::values;
use super::{Lowered, Lowering, NodeCapability, Scope, add, vocabulary};
use crate::ManaColor;

/// Produce one mode per distribution. The enclosing frame installs the
/// returned body on an otherwise complete activation; the payment stays on
/// that activation, not on any individual mode.
pub(in crate::oracle_node) fn modes(
    production: &ir::ManaProduction,
    kind: ProgramKind,
) -> Option<super::super::NodeBody> {
    if let ir::ManaProduction::ChooseOne(options) = production {
        return unkeyed_modes(options, kind);
    }
    let (colors, amount, distinct) = match production {
        ir::ManaProduction::Repeat {
            amount: ir::Expr::Constant(amount),
            production,
            choice: ir::ManaChoiceTiming::EachUnit,
        } => {
            let ir::ManaProduction::ChooseOne(options) = production.as_ref() else {
                return None;
            };
            let colors = colors(options)?;
            (colors, u16::try_from(*amount).ok()?, false)
        }
        ir::ManaProduction::DifferentColors(amount) => {
            (ManaColor::ALL.to_vec(), u16::try_from(*amount).ok()?, true)
        }
        ir::ManaProduction::Repeat { .. }
        | ir::ManaProduction::Amount { .. }
        | ir::ManaProduction::All(..)
        | ir::ManaProduction::ChooseOne(..)
        | ir::ManaProduction::Primitive { .. }
        | ir::ManaProduction::SameTypeAsProduced
        | ir::ManaProduction::CouldProduce { .. }
        | ir::ManaProduction::CommanderIdentity
        | ir::ManaProduction::ColorsAmong { .. }
        | ir::ManaProduction::ManaCostOf(..)
        | ir::ManaProduction::SymbolsOf(..)
        | ir::ManaProduction::OtherColor
        | ir::ManaProduction::LostThisWay(..)
        | ir::ManaProduction::LastNoted { .. }
        | ir::ManaProduction::DraftNotedColor(..) => return None,
    };
    if amount == 0
        || amount > MAXIMUM_BOUNDED_ITEMS
        || (distinct && usize::from(amount) > colors.len())
    {
        return None;
    }
    let mut distributions = vec![Vec::new()];
    for _ in 0..amount {
        let mut next = Vec::new();
        for prefix in &distributions {
            let start = prefix
                .last()
                .map_or(0, |&last| if distinct { last + 1 } else { last });
            for index in start..colors.len() {
                let mut output = prefix.clone();
                output.push(index);
                next.push(output);
                if next.len() > usize::from(MAXIMUM_BOUNDED_ITEMS) {
                    return None;
                }
            }
        }
        distributions = next;
    }
    let bodies = distributions
        .into_iter()
        .map(|distribution| {
            let mut scope = Scope::default();
            let player = scope.controller();
            for (index, color) in colors.iter().enumerate() {
                let count = distribution
                    .iter()
                    .filter(|&&chosen| chosen == index)
                    .count();
                if count == 0 {
                    continue;
                }
                let resource = scope.emitter.constant(crate::compiler_mana::mana_kind_tag(
                    crate::catalog_builder::mana_color_kind(*color),
                ));
                let count = scope
                    .emitter
                    .constant(i64::try_from(count).expect("bounded mana count"));
                add(&mut scope, player, resource, count);
            }
            super::super::NodeBody::from_program(scope.emitter.finish(kind))
        })
        .gather();
    Some(super::super::frame::modal_body(
        1,
        1,
        false,
        bodies,
        Vec::new(),
    ))
}

/// One mode for each printed alternative, where no produced kind identifies
/// an alternative at activation, as in "Add {W}{W}, {W}{B}, or {B}{B}". An
/// activation reads at most six alternatives.
fn unkeyed_modes(
    options: &[ir::ManaProduction],
    kind: ProgramKind,
) -> Option<super::super::NodeBody> {
    if !(2..=ManaColor::ALL.len() + 1).contains(&options.len()) {
        return None;
    }
    let outputs = options
        .iter()
        .map(fixed_output)
        .collect::<Option<Vec<_>>>()?;
    if super::choice_keys(&outputs).is_some() {
        return None;
    }
    let bodies = outputs
        .into_iter()
        .map(|output| {
            let mut scope = Scope::default();
            let player = scope.controller();
            for unit in output {
                let resource = scope.emitter.constant(unit as i64);
                let count = scope.emitter.constant(1);
                add(&mut scope, player, resource, count);
            }
            super::super::NodeBody::from_program(scope.emitter.finish(kind))
        })
        .gather();
    Some(super::super::frame::modal_body(
        1,
        1,
        false,
        bodies,
        Vec::new(),
    ))
}

/// The units of one alternative of fixed symbols.
fn fixed_output(production: &ir::ManaProduction) -> Option<Vec<ManaColor>> {
    let parts = if let ir::ManaProduction::All(parts) = production {
        parts.as_slice()
    } else {
        std::slice::from_ref(production)
    };
    let mut units = Vec::new();
    for part in parts {
        let ir::ManaProduction::Amount {
            color,
            amount: ir::Expr::Constant(amount),
        } = part
        else {
            return None;
        };
        let amount = usize::try_from(*amount).ok()?;
        if amount == 0 || units.len() + amount > usize::from(MAXIMUM_BOUNDED_ITEMS) {
            return None;
        }
        let unit = super::unit_color(vocabulary::fixed_mana_kind(color)?);
        units.extend(std::iter::repeat_n(unit, amount));
    }
    (!units.is_empty()).then_some(units)
}

/// The amount of mana whose color is a choice or a record, not a symbol.
pub(super) fn chosen_amount(production: &ir::ManaProduction) -> Option<&ir::Expr> {
    if let ir::ManaProduction::Amount {
        color: ir::ManaColor::Chosen,
        amount,
    } = production
    {
        return Some(amount);
    }
    if let ir::ManaProduction::Repeat {
        amount,
        production,
        choice: _,
    } = production
        && matches!(super::one_unit(production), Some(ir::ManaColor::Chosen))
    {
        return Some(amount);
    }
    None
}

/// An activated ability that announces no target and does not use the stack
/// adds its mana as a mana ability, so it names every choice as it is
/// activated (rule 605.3b).
fn mana_ability(lowering: &Lowering, scope: &Scope) -> bool {
    scope.resolution == Resolution::Activated
        && !scope.bindings.announces()
        && !lowering.stack_activation
}

/// Mana of a color that the card does not print: the color this resolution
/// chooses (rule 608.2d), which a mana ability names at activation (rule
/// 605.3b), or the color that the source records (rule 106.5).
pub(super) fn chosen_color_mana(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    production: &ir::ManaProduction,
    amount: &ir::Expr,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering, gap: &'static str| {
        Err(lowering.refuse("ManaProduction", production, NodeCapability::Engine(gap)))
    };
    if let ir::Expr::CountManaSymbols { colors, objects } = amount
        && colors.contains(&ir::ManaColor::Chosen)
    {
        if colors.as_slice() != [ir::ManaColor::Chosen]
            || !matches!(scope.choice, Some(Choice::Color))
            || !mana_ability(lowering, scope)
        {
            return refuse(lowering, "devotion to a color chosen for the mana");
        }
        scope.choice = None;
        return activation_devotion(lowering, scope, player, production, objects);
    }
    if matches!(scope.choice, Some(Choice::Color)) {
        if mana_ability(lowering, scope) {
            scope.choice = None;
            let colors = ManaColor::ALL.to_vec();
            return activation_color(lowering, scope, player, production, colors, amount);
        }
        if !matches!(
            scope.resolution,
            Resolution::Spell | Resolution::Activated | Resolution::Triggered
        ) || scope.extent == Extent::Branch
            || scope.mana_restriction.is_some()
        {
            return refuse(lowering, "chosen mana color in this resolution");
        }
        let color = super::super::chosen_filter::color(scope);
        let count = lowering.field("amount", |lowering| {
            values::nonnegative(lowering, scope, amount)
        })?;
        apply(
            scope,
            ActionKind::ProduceColoredMana,
            vec![player, color, count],
            1,
        );
        return Ok(());
    }
    if !lowering.single_entry_value().is_some_and(|kind| {
        kind == crate::EntryValueKind::Color || kind.excluded_color_index().is_some()
    }) {
        return refuse(lowering, "mana of a chosen color that nothing records");
    }
    if !mana_ability(lowering, scope) {
        return refuse(
            lowering,
            "mana of the recorded color outside a mana ability",
        );
    }
    sole_choice(lowering, scope, player, production)?;
    let count = activation_amount(lowering, scope, production, amount)?;
    let Some(source) = scope.source_object() else {
        return refuse(lowering, "recorded color of a departed source");
    };
    let color = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: color,
        kind: QueryKind::ObjectChosenColor,
        inputs: vec![source],
    });
    // Without a recorded color the query gives the colorless kind, and the
    // ability adds no mana (rule 106.5).
    let absent = scope.emitter.constant(ManaColor::Colorless as i64);
    let recorded = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: recorded,
        left: color,
        right: absent,
        comparison: IntegerComparison::NotEqual,
    });
    scope.emitter.open_block();
    add(scope, player, color, count);
    let then_operations = scope.emitter.close_block();
    scope.emitter.push(Operation::If {
        condition: recorded,
        then_operations,
        else_operations: Vec::new(),
    });
    Ok(())
}

/// "One mana of any color among legendary creatures you control", or among
/// cards in your graveyard: the activation names a color, and the engine
/// offers only the colors of those objects (rules 106.7 and 605.3b).
pub(super) fn color_among(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    production: &ir::ManaProduction,
    objects: &ir::ObjectSet,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering, gap| {
        Err(lowering.refuse("ManaProduction", production, NodeCapability::Engine(gap)))
    };
    // Only an activation narrows its choice; a resolving program asks for a
    // color of all five.
    if scope.resolution != super::super::bindings::Resolution::Activated {
        return refuse(
            lowering,
            "a mana color among the colors of objects as a program resolves",
        );
    }
    let itself = ir::ObjectFilter::SameObject(ir::ObjectRef::Source);
    let (filter, place) = if let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    {
        (filter, vizier_content_magic::TargetObjectDomain::Permanent)
    } else if let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
        kind: ir::ObjectKind::Card,
        filter,
    } = objects
    {
        (
            filter,
            vizier_content_magic::TargetObjectDomain::ControllerGraveyard,
        )
    } else if let ir::ObjectSet::One(ir::ObjectRef::Source) = objects {
        (&itself, vizier_content_magic::TargetObjectDomain::Permanent)
    } else if linked_exiles(objects) {
        // "The exiled cards' colors", and "the exiled card's colors", which
        // names the one card of the record.
        (
            &ir::ObjectFilter::Any,
            vizier_content_magic::TargetObjectDomain::ExiledWithSource,
        )
    } else {
        return refuse(
            lowering,
            "a mana color among the colors of cards in this zone",
        );
    };
    let reads = filter::Reads {
        source: true,
        names: true,
        ..filter::Reads::default()
    };
    let mut predicate = if matches!(filter, ir::ObjectFilter::Any) {
        colored_objects(place)
    } else {
        super::super::cost::object_predicate(
            lowering,
            filter,
            reads,
            "mana color object predicate",
        )?
    };
    if let crate::TargetSpecPredicate::ObjectMatching { domain, .. } = &mut predicate {
        *domain = place;
    }
    // The catalog registers the subtypes of a program, not of this predicate.
    if matches!(
        &predicate,
        crate::TargetSpecPredicate::ObjectMatching { inputs, .. }
            if inputs
                .iter()
                .any(|input| matches!(input, crate::TargetSpecPredicateInput::Subtype(_)))
    ) {
        return refuse(lowering, "a mana color among permanents of a named subtype");
    }
    activation_color(
        lowering,
        scope,
        player,
        production,
        ManaColor::ALL.to_vec(),
        &ir::Expr::Constant(1),
    )?;
    scope.mana_colors_among = Some(predicate);
    Ok(())
}

/// "Add one mana of any color. If [condition], add two mana of any one color
/// instead." Both branches offer the same colors, so the activation names one
/// and the condition decides the amount. `None` is an instruction of another
/// shape. Work: the printed options.
pub(in crate::oracle_node) fn conditional_amount(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Option<Lowered<()>> {
    let ir::ManaProduction::Repeat {
        amount: ir::Expr::Constant(more),
        choice: ir::ManaChoiceTiming::Once,
        production,
    } = added(then)?
    else {
        return None;
    };
    let fewer = added(otherwise)?;
    let ir::ManaProduction::ChooseOne(options) = fewer else {
        return None;
    };
    if !mana_ability(lowering, scope)
        || scope.choice.is_some()
        || !same_ir(production.as_ref(), fewer)
    {
        return None;
    }
    let colors = colors(options)?;
    let extent = std::mem::replace(&mut scope.extent, Extent::Whole);
    let lowered = either_amount(lowering, scope, condition, (*more, fewer), colors);
    scope.extent = extent;
    Some(lowered)
}

/// The mana of a program that only adds mana for its controller.
fn added(program: &ir::Program) -> Option<&ir::ManaProduction> {
    let [instruction] = program.instructions.as_slice() else {
        return None;
    };
    super::controller_production(instruction)
}

fn either_amount(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    (more, production): (i64, &ir::ManaProduction),
    colors: Vec<ManaColor>,
) -> Lowered<()> {
    let player = scope.controller();
    sole_choice(lowering, scope, player, production)?;
    // The two branches are one production.
    scope.mana_productions = scope.mana_productions.saturating_add(1);
    scope.mana_choice = Some(colors);
    let chosen = scope.emitter.parameter(ValueType::Int);
    let holds = lowering.field("condition", |lowering| {
        super::super::flow::lower_condition(lowering, scope, condition)
    })?;
    let more = scope.emitter.constant(more);
    let one = scope.emitter.constant(1);
    let validation = scope
        .emitter
        .constant(vizier_rules::RESOURCE_VALIDATION_NONE);
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::AddValidatedResource));
    let add = |count| Operation::ApplyAction {
        kind: ActionKind::AddValidatedResource,
        inputs: vec![player, chosen, count, validation],
        continuation_slot: None,
        item_bound: 1,
    };
    scope.emitter.push(Operation::If {
        condition: holds,
        then_operations: vec![add(more)],
        else_operations: vec![add(one)],
    });
    Ok(())
}

/// The activation carries one choice of mana kind, and the payment reads it
/// before any effect of the ability.
fn sole_choice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    production: &ir::ManaProduction,
) -> Lowered<()> {
    if scope.extent == Extent::Branch
        || scope.mana_choice.is_some()
        || player != scope.controller()
        || !scope.emitter.body_is_empty()
    {
        return Err(lowering.refuse(
            "ManaProduction",
            production,
            NodeCapability::Engine("a mana color choice beside another effect"),
        ));
    }
    Ok(())
}

/// An amount that the payment can evaluate. It gives a mana program the
/// controller and the source, and no other input.
fn activation_amount(
    lowering: &mut Lowering,
    scope: &mut Scope,
    production: &ir::ManaProduction,
    amount: &ir::Expr,
) -> Lowered<Register> {
    let controller = scope.controller();
    let before = scope.emitter.parameters().len();
    let count = lowering.field("amount", |lowering| {
        values::nonnegative(lowering, scope, amount)
    })?;
    let added = scope.emitter.parameters()[before..].to_vec();
    // Only a resolving frame answers this read, and a payment has none.
    if scope.emitter.effects().any(|operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::ResolvingSourceCounterCount,
                ..
            }
        )
    }) {
        return Err(lowering.refuse(
            "ManaProduction",
            production,
            NodeCapability::Engine("source counters read by a mana ability"),
        ));
    }
    // The X of the ability, such as the number of counters that the cost
    // removes (rule 107.3a), is a number that the payment holds.
    let announced = scope.bindings.announced_x;
    for parameter in added {
        if parameter != controller
            && Some(parameter) != announced
            && (parameter.value_type != ValueType::Object
                || scope.source_object() != Some(parameter))
        {
            return Err(lowering.refuse(
                "ManaProduction",
                production,
                NodeCapability::Engine("mana amount from a value that a payment does not give"),
            ));
        }
    }
    Ok(count)
}

/// "Add X mana of any one color": the activation names the color, and the
/// payment reads the amount as it reads the ability (rule 605.3b). One read
/// and one action, whatever the amount.
pub(super) fn activation_color(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    production: &ir::ManaProduction,
    colors: Vec<ManaColor>,
    amount: &ir::Expr,
) -> Lowered<()> {
    let validation = vizier_rules::RESOURCE_VALIDATION_NONE;
    activation_mana(
        lowering, scope, player, production, colors, amount, validation,
    )
}

/// "Add X mana in any combination of {G} and/or {W}": the activation names
/// how the amount is divided among the colors. The program adds the amount of
/// one kind, and the engine divides it.
pub(super) fn activation_division(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    production: &ir::ManaProduction,
    colors: Vec<ManaColor>,
    amount: &ir::Expr,
) -> Lowered<()> {
    let validation = vizier_rules::RESOURCE_VALIDATION_COMBINATION;
    activation_mana(
        lowering, scope, player, production, colors, amount, validation,
    )
}

fn activation_mana(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    production: &ir::ManaProduction,
    colors: Vec<ManaColor>,
    amount: &ir::Expr,
    validation: i64,
) -> Lowered<()> {
    sole_choice(lowering, scope, player, production)?;
    // The named color is the parameter after the player; the amount can add
    // the source after it (`validate::valid_mana_ability_parameters`).
    scope.mana_choice = Some(colors);
    let chosen = scope.emitter.parameter(ValueType::Int);
    let count = activation_amount(lowering, scope, production, amount)?;
    let validation = scope.emitter.constant(validation);
    apply(
        scope,
        ActionKind::AddValidatedResource,
        vec![player, chosen, count, validation],
        1,
    );
    Ok(())
}

/// "Add an amount of mana of that color equal to your devotion to that color"
/// in a mana ability. The activation names the color (rule 605.3b), and the
/// program adds the count of that color's symbols (rule 700.5). It makes one
/// pass over the objects for each of the five colors.
fn activation_devotion(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    production: &ir::ManaProduction,
    objects: &ir::ObjectSet,
) -> Lowered<()> {
    sole_choice(lowering, scope, player, production)?;
    scope.mana_choice = Some(ManaColor::ALL.to_vec());
    let chosen = scope.emitter.parameter(ValueType::Int);
    let mut counted = Vec::with_capacity(ManaColor::ALL.len());
    for color in [
        ir::ManaColor::White,
        ir::ManaColor::Blue,
        ir::ManaColor::Black,
        ir::ManaColor::Red,
        ir::ManaColor::Green,
    ] {
        let kind = vocabulary::mana_kind(lowering, &color)?;
        let symbols = ir::Expr::CountManaSymbols {
            objects: Box::new(objects.clone()),
            colors: vec![color],
        };
        let count = activation_amount(lowering, scope, production, &symbols)?;
        counted.push((kind, count));
    }
    let validation = scope
        .emitter
        .constant(vizier_rules::RESOURCE_VALIDATION_NONE);
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::AddValidatedResource));
    for (kind, count) in counted {
        let kind = scope
            .emitter
            .constant(crate::compiler_mana::mana_kind_tag(kind));
        let named = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::CompareInt {
            out: named,
            comparison: IntegerComparison::Equal,
            left: chosen,
            right: kind,
        });
        scope.emitter.push(Operation::If {
            condition: named,
            then_operations: vec![Operation::ApplyAction {
                kind: ActionKind::AddValidatedResource,
                inputs: vec![player, chosen, count, validation],
                continuation_slot: None,
                item_bound: 1,
            }],
            else_operations: Vec::new(),
        });
    }
    Ok(())
}

/// "Choose a color of a permanent you control. Add one mana of that color.",
/// or of a card in your graveyard. The two instructions are one choice among
/// the colors of those objects (rules 106.7 and 605.3b).
pub(in crate::oracle_node) fn choice_among(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &ir::Program,
) -> Option<Lowered<()>> {
    let (kind, terms, operation) = super::super::chosen::controlled_choice(program)?;
    let ir::Operation::AddMana {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        mana,
        restriction: None,
    } = operation
    else {
        return None;
    };
    if !matches!(kind, ir::ValueKind::Color)
        || !super::super::chosen::exactly(terms, 1)
        || !matches!(
            mana,
            ir::ManaProduction::Amount {
                color: ir::ManaColor::Chosen,
                amount: ir::Expr::Constant(1),
            }
        )
        || scope.extent != Extent::Whole
    {
        return None;
    }
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = terms.options.as_slice()
    else {
        return None;
    };
    if family != "ChoosableColor" {
        return None;
    }
    let objects = match (form.as_str(), operands.as_slice()) {
        ("ColorAmoungPermanents", [ir::Operand::Objects(objects)]) => objects.clone(),
        (
            "ColorsOfCardsInPlayersGraveyard",
            [
                ir::Operand::Filter(filter),
                ir::Operand::Player(ir::PlayerRef::AbilityController),
            ],
        ) => ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
            kind: ir::ObjectKind::Card,
            filter: filter.clone(),
        },
        _ => return None,
    };
    let player = scope.controller();
    // The two instructions are the one production of this program.
    scope.mana_productions = scope.mana_productions.saturating_add(1);
    Some(color_among(lowering, scope, player, mana, &objects))
}

/// "One mana of any color in your commander's color identity": an activation
/// choice among the colors of that identity (rules 106.7 and 903.4).
pub(super) fn commander_identity(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    production: &ir::ManaProduction,
) -> Lowered<()> {
    if scope.resolution != super::super::bindings::Resolution::Activated {
        return Err(lowering.refuse(
            "ManaProduction",
            production,
            NodeCapability::Engine("a commander color as a program resolves"),
        ));
    }
    let predicate = colored_objects(vizier_content_magic::TargetObjectDomain::CommanderIdentity);
    activation_color(
        lowering,
        scope,
        player,
        production,
        ManaColor::ALL.to_vec(),
        &ir::Expr::Constant(1),
    )?;
    scope.mana_colors_among = Some(predicate);
    Ok(())
}

/// Every object of the domain that can give a color: a colorless object
/// gives none (rule 105.4).
fn colored_objects(domain: vizier_content_magic::TargetObjectDomain) -> crate::TargetSpecPredicate {
    crate::TargetSpecPredicate::ObjectMatching {
        domain,
        predicate: vizier_rules::ObjectPredicate::Not(Box::new(
            vizier_rules::ObjectPredicate::Colorless,
        )),
        inputs: Vec::new(),
    }
}

/// The cards on the exile record of the source, or the first of them.
fn linked_exiles(objects: &ir::ObjectSet) -> bool {
    let record = |objects: &ir::ObjectSet| {
        matches!(
            objects,
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Exile),
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::ExiledWith(ir::ObjectRef::Source),
            }
        )
    };
    if let ir::ObjectSet::One(ir::ObjectRef::Query { objects, index: 0 }) = objects {
        record(objects)
    } else {
        record(objects)
    }
}

pub(super) fn colors(options: &[ir::ManaProduction]) -> Option<Vec<ManaColor>> {
    if !(2..=5).contains(&options.len()) {
        return None;
    }
    let mut colors = Vec::with_capacity(options.len());
    for option in options {
        let color = vocabulary::fixed_color(super::one_unit(option)?)?;
        if color == ManaColor::Colorless || colors.contains(&color) {
            return None;
        }
        colors.push(color);
    }
    Some(colors)
}

/// A resolution choice divides the exact casting-payment snapshot's mana
/// value. The choice declaration and query share object index zero.
pub(super) fn paid_split(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    production: &ir::ManaProduction,
) -> Lowered<()> {
    use super::super::payment_input::PaidObject;
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "ManaProduction",
            production,
            NodeCapability::Engine("a color choice for each mana of this amount"),
        )
    };
    let ir::ManaProduction::Repeat {
        amount,
        production: repeated,
        choice: ir::ManaChoiceTiming::EachUnit,
    } = production
    else {
        return Err(refuse(lowering));
    };
    let ir::ManaProduction::ChooseOne(options) = repeated.as_ref() else {
        return Err(refuse(lowering));
    };
    let Some(colors) = colors(options).filter(|c| c.len() == 2) else {
        return Err(refuse(lowering));
    };
    let ir::Expr::ObjectProperty {
        object,
        property: ir::Property::ManaValue,
        information: ir::Information::CurrentOrLastKnown,
    } = amount
    else {
        return Err(refuse(lowering));
    };
    if scope.resolution != Resolution::Spell
        || scope.extent != Extent::Whole
        || !matches!(
            scope.payment_input,
            Some(PaidObject::Casting | PaidObject::CastingSacrifice)
        )
        || scope.number_choice.is_some()
        || scope.variable_x
        || scope.mana_restriction.is_some()
        || player != scope.controller()
        || super::super::payment_input::object(scope, object).is_none()
    {
        return Err(refuse(lowering));
    }
    let amount = values::lower_int(lowering, scope, amount)?;
    let chosen = scope.emitter.parameter(ValueType::Int);
    let first = scope.emitter.constant(crate::compiler_mana::mana_kind_tag(
        crate::catalog_builder::mana_color_kind(colors[0]),
    ));
    add(scope, player, first, chosen);
    let rest = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedSubtract {
        out: rest,
        left: amount,
        right: chosen,
    });
    let second = scope.emitter.constant(crate::compiler_mana::mana_kind_tag(
        crate::catalog_builder::mana_color_kind(colors[1]),
    ));
    add(scope, player, second, rest);
    scope.number_choice = Some(Box::new(crate::ResolutionNumberChoiceDefinition {
        variable: 1,
        minimum: crate::ResolutionNumberExpression::Constant(0),
        maximum: crate::ResolutionNumberExpression::ObjectManaValue { object_index: 0 },
    }));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::payment_input::PaidObject;

    fn unit(color: ir::ManaColor) -> ir::ManaProduction {
        ir::ManaProduction::Amount {
            color,
            amount: ir::Expr::Constant(1),
        }
    }
    fn repeated(amount: ir::Expr, options: Vec<ir::ManaProduction>) -> ir::ManaProduction {
        ir::ManaProduction::Repeat {
            amount,
            production: Box::new(ir::ManaProduction::ChooseOne(options)),
            choice: ir::ManaChoiceTiming::EachUnit,
        }
    }
    fn paid_amount(component: u32) -> ir::Expr {
        ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Query {
                objects: Box::new(ir::ObjectSet::CostObjects {
                    payment: ir::PaymentRef::Casting { ability: 0 },
                    component: vec![component],
                    view: ir::CostObjectView::Inputs,
                    phase: ir::ObjectPhase::Before,
                }),
                index: 0,
            },
            property: ir::Property::ManaValue,
            information: ir::Information::CurrentOrLastKnown,
        }
    }
    #[test]
    fn distributions_and_distinct_colors_preserve_order_and_bounds() {
        let production = repeated(
            ir::Expr::Constant(3),
            vec![unit(ir::ManaColor::Red), unit(ir::ManaColor::Green)],
        );
        let body = modes(&production, ProgramKind::ActivatedCost).unwrap();
        let choice = body.modes.unwrap();
        assert_eq!(
            (choice.minimum, choice.maximum, choice.modes.len()),
            (1, 1, 4)
        );
        let outputs: Vec<Vec<i64>> = choice
            .modes
            .iter()
            .map(|mode| {
                mode.program
                    .operations
                    .iter()
                    .filter_map(|op| {
                        if let Operation::ConstInt { value, .. } = op {
                            Some(*value)
                        } else {
                            None
                        }
                    })
                    .collect()
            })
            .collect();
        assert_eq!(outputs[1], vec![3, 2, 4, 1]);
        for mode in choice.modes {
            crate::default_ruleset()
                .unwrap()
                .verify(&mode.program)
                .unwrap();
        }
        assert_eq!(modes_for_distinct(2), 10);
        assert_eq!(modes_for_distinct(5), 1);
        assert!(
            modes(
                &ir::ManaProduction::DifferentColors(6),
                ProgramKind::ActivatedCost
            )
            .is_none()
        );
        assert!(
            modes(
                &repeated(
                    ir::Expr::Constant(i64::from(MAXIMUM_BOUNDED_ITEMS) + 1),
                    vec![unit(ir::ManaColor::Red), unit(ir::ManaColor::Green)]
                ),
                ProgramKind::ActivatedCost
            )
            .is_none()
        );
        assert!(
            modes(
                &repeated(
                    ir::Expr::Constant(2),
                    vec![unit(ir::ManaColor::Red), unit(ir::ManaColor::Red)]
                ),
                ProgramKind::ActivatedCost
            )
            .is_none()
        );
        assert!(
            modes(
                &repeated(
                    ir::Expr::Constant(2),
                    vec![unit(ir::ManaColor::Red), unit(ir::ManaColor::Colorless)]
                ),
                ProgramKind::ActivatedCost
            )
            .is_none()
        );
    }
    fn modes_for_distinct(amount: u32) -> usize {
        modes(
            &ir::ManaProduction::DifferentColors(amount),
            ProgramKind::ActivatedCost,
        )
        .unwrap()
        .modes
        .unwrap()
        .modes
        .len()
    }

    #[test]
    fn five_color_each_unit_permits_repeats_and_different_colors_excludes_them() {
        let options = vec![
            unit(ir::ManaColor::White),
            unit(ir::ManaColor::Blue),
            unit(ir::ManaColor::Black),
            unit(ir::ManaColor::Red),
            unit(ir::ManaColor::Green),
        ];
        let repeated = modes(
            &repeated(ir::Expr::Constant(2), options),
            ProgramKind::ActivatedCost,
        )
        .unwrap()
        .modes
        .unwrap();
        assert_eq!(repeated.modes.len(), 15);
        let doubles = repeated
            .modes
            .iter()
            .filter(|mode| {
                let amounts = mode
                    .program
                    .operations
                    .iter()
                    .filter_map(|op| {
                        if let Operation::ConstInt { value, .. } = op {
                            Some(*value)
                        } else {
                            None
                        }
                    })
                    .skip(1)
                    .step_by(2);
                amounts.eq([2])
            })
            .count();
        assert_eq!(doubles, 5);
        let distinct = modes(
            &ir::ManaProduction::DifferentColors(2),
            ProgramKind::ActivatedCost,
        )
        .unwrap()
        .modes
        .unwrap();
        assert_eq!(distinct.modes.len(), 10);
        for mode in distinct.modes {
            let kinds: Vec<_> = mode
                .program
                .operations
                .iter()
                .filter_map(|op| {
                    if let Operation::ConstInt { value, .. } = op {
                        Some(*value)
                    } else {
                        None
                    }
                })
                .step_by(2)
                .collect();
            assert_eq!(kinds.len(), 2);
            assert_ne!(kinds[0], kinds[1]);
            crate::default_ruleset()
                .unwrap()
                .verify(&mode.program)
                .unwrap();
        }
    }

    // Oracle Grammar issue 60. Both operands previously parsed as EachUnit.
    #[test]
    fn unrestricted_production_keeps_the_printed_color_constraint() {
        use crate::oracle_node::{CompilePath, tests::probe_source};
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for (text, count) in [
            ("{T}: Add two mana of different colors.", 10),
            ("{T}: Add two mana in any combination of colors.", 15),
        ] {
            let source = probe_source("Artifact", text);
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node, "{result:?}");
            let card = result.unwrap();
            let ability = &card.abilities[0];
            assert_eq!(ability.modes.len(), count);
            assert!(
                ability
                    .spec
                    .activation
                    .as_ref()
                    .unwrap()
                    .mana_spend_restrictions
                    .is_empty()
            );
            for mode in &ability.modes {
                rules.verify(&mode.program).unwrap();
            }
        }
    }

    #[test]
    fn granted_mana_modes_retain_the_restriction_and_separate_keyword() {
        use crate::oracle_node::{CompilePath, tests::probe_source};
        let mut source = probe_source(
            "Enchantment — Aura",
            "Enchant legendary creature\nEnchanted creature has ward {2} and \"{T}: Add five mana in any combination of colors. Spend this mana only to cast spells.\"",
        );
        source.keywords = vec!["Enchant".into()];
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let grants = card
            .abilities
            .iter()
            .filter(|a| !a.intrinsic)
            .collect::<Vec<_>>();
        assert_eq!(grants.len(), 2);
        assert_ne!(grants[0].ordinal, grants[1].ordinal);
        assert!(grants[0].spec.trigger.is_some());
        assert_eq!(grants[1].modes.len(), 126);
        assert_eq!(
            grants[1]
                .spec
                .activation
                .as_ref()
                .unwrap()
                .mana_spend_restrictions,
            [crate::ManaSpendRestrictionSpec::cast_any()]
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn repeated_two_color_normal_compile_emits_choice_programs() {
        use crate::oracle_node::{CompilePath, tests::probe_source};
        let source = probe_source(
            "Artifact",
            "{T}, Sacrifice a Forest: Add three mana in any combination of {R} and/or {G}.",
        );
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|ability| ability.spec.mode_choice.is_some())
            .unwrap();
        let choice = ability.spec.mode_choice.as_ref().unwrap();
        assert_eq!(
            (choice.minimum, choice.maximum, choice.modes.len()),
            (1, 1, 4)
        );
        assert!(ability.spec.effects.is_empty());
        assert_eq!(ability.modes.len(), 4);
        for mode in &ability.modes {
            rules.verify(&mode.program).unwrap();
        }
    }

    #[test]
    fn paid_split_binds_exact_object_and_number_choice() {
        let production = repeated(
            paid_amount(0),
            vec![unit(ir::ManaColor::Black), unit(ir::ManaColor::Red)],
        );
        let mut scope = Scope {
            resolution: Resolution::Spell,
            extent: Extent::Whole,
            payment_input: Some(PaidObject::Casting),
            ..Scope::default()
        };
        let player = scope.controller();
        paid_split(&mut Lowering::default(), &mut scope, player, &production).unwrap();
        let choice = scope.number_choice.as_ref().unwrap();
        assert_eq!(choice.variable, 1);
        assert!(matches!(
            choice.maximum,
            crate::ResolutionNumberExpression::ObjectManaValue { object_index: 0 }
        ));
        let paid = scope.paid_object.unwrap();
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert_eq!(program.parameters[1], paid);
        assert!(program.operations.iter().any(|op| matches!(op, Operation::Query { kind: QueryKind::ObjectManaValue, inputs, .. } if inputs == &[paid])));
        assert_eq!(
            program
                .operations
                .iter()
                .filter(|op| matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::AddResource,
                        ..
                    }
                ))
                .count(),
            2
        );
        crate::default_ruleset().unwrap().verify(&program).unwrap();
        for amount in [paid_amount(1), ir::Expr::Constant(3)] {
            let mut scope = Scope {
                resolution: Resolution::Spell,
                extent: Extent::Whole,
                payment_input: Some(PaidObject::Casting),
                ..Scope::default()
            };
            let player = scope.controller();
            assert!(
                paid_split(
                    &mut Lowering::default(),
                    &mut scope,
                    player,
                    &repeated(
                        amount,
                        vec![unit(ir::ManaColor::Black), unit(ir::ManaColor::Red)]
                    )
                )
                .is_err()
            );
        }
    }

    #[test]
    fn paid_split_normal_compile_path() {
        use crate::oracle_node::{CompilePath, tests::probe_source};
        let source = probe_source(
            "Instant",
            "As an additional cost to cast this spell, sacrifice a creature.\nAdd X mana in any combination of {B} and/or {R}, where X is the sacrificed creature's mana value.",
        );
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|a| a.resolution_number_choice.is_some())
            .unwrap();
        assert!(ability.spec.effects.is_empty());
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::Query {
                kind: QueryKind::ObjectManaValue,
                ..
            }
        )));
    }
}

#[cfg(test)]
mod fixed_paid_mana_tests {
    use crate::oracle_node::{CompilePath, tests::probe_source};
    use vizier_rules::{ActionKind, Operation, QueryKind, ValueType};

    #[test]
    fn fixed_paid_mana_normal_compile_retains_snapshot() {
        let source = probe_source(
            "Instant",
            "As an additional cost to cast this spell, sacrifice a creature.\nAdd an amount of {B} equal to the sacrificed creature's mana value.",
        );
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|ability| {
                ability.program.operations.iter().any(|op| {
                    matches!(
                        op,
                        Operation::Query {
                            kind: QueryKind::ObjectManaValue,
                            ..
                        }
                    )
                })
            })
            .unwrap();
        assert!(ability.spec.effects.is_empty());
        assert!(matches!(ability.spec.additional_costs.as_slice(),
            [crate::AdditionalCostSpec::Sacrifice(crate::TargetSpecPredicate::PermanentTypes(types))]
                if types == &[crate::PermanentType::Creature]));
        assert!(
            ability
                .program
                .parameters
                .iter()
                .any(|p| p.value_type == ValueType::Object)
        );
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                ..
            }
        )));
        rules.verify(&ability.program).unwrap();
    }
}

#[cfg(test)]
mod resolution_choice_tests {
    use crate::oracle_node::{CompilePath, tests::probe_source};
    use vizier_rules::{ActionKind, DecisionKind, Operation, QueryKind};

    #[test]
    fn resolution_color_choice_refuses_incomplete_or_duplicate_domains() {
        use crate::oracle_node::bindings::{Extent, Resolution, Scope};
        use oracle_ir_grammar::model::ir;
        let unit = |color| ir::ManaProduction::Amount {
            color,
            amount: ir::Expr::Constant(1),
        };
        for options in [
            vec![unit(ir::ManaColor::Red), unit(ir::ManaColor::Colorless)],
            vec![
                unit(ir::ManaColor::White),
                unit(ir::ManaColor::Blue),
                unit(ir::ManaColor::Black),
                unit(ir::ManaColor::Red),
                unit(ir::ManaColor::Red),
            ],
        ] {
            let production = ir::ManaProduction::Repeat {
                amount: ir::Expr::Constant(3),
                choice: ir::ManaChoiceTiming::Once,
                production: Box::new(ir::ManaProduction::ChooseOne(options)),
            };
            let mut scope = Scope {
                resolution: Resolution::Spell,
                extent: Extent::Whole,
                ..Scope::default()
            };
            let player = scope.controller();
            assert!(
                super::super::lower_production(
                    &mut crate::oracle_node::context::Lowering::default(),
                    &mut scope,
                    player,
                    &production
                )
                .is_err()
            );
        }
    }

    #[test]
    fn sacrifice_restricted_mana_normal_compile_and_catalog() {
        let source = probe_source(
            "Sorcery",
            "As an additional cost to cast this spell, sacrifice a creature.\nAdd X mana of any one color, where X is 1 plus the sacrificed creature's mana value. Spend this mana only to cast creature spells.",
        );
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|ability| {
                ability.program.operations.iter().any(|op| {
                    matches!(
                        op,
                        Operation::Choose {
                            kind: DecisionKind::Color,
                            ..
                        }
                    )
                })
            })
            .unwrap();
        assert_eq!(
            ability.spec.resolution_mana_spend_restrictions,
            [crate::ManaSpendRestrictionSpec::cast_card_type(
                crate::RegionCardType::Permanent(crate::PermanentType::Creature)
            )]
        );
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::Query {
                kind: QueryKind::ObjectManaValue,
                ..
            }
        )));
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::ProduceColoredMana,
                ..
            }
        )));
        rules.verify(&ability.program).unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        assert!(
            catalog
                .abilities
                .iter()
                .any(|ability| !ability.resolution_mana_spend_restrictions.is_empty())
        );
    }
}
