//! Owner of `ir::Operation::ChooseObjects`: a player's choice among
//! objects as an ability resolves.
//!
//! Rule 608.2d: if an effect requires a player to choose, that player makes
//! the choice as the effect is performed. The program applies
//! `ObjectSelection` to the objects the filter keeps. The action waits for
//! the player's choice and captures the chosen set, which a later
//! `ObjectSet::Selected` reads. The choice requires as many objects as the
//! count names, or all of them when fewer qualify. A card choice can also
//! name "up to" a number of cards.
//!
//! `choose_domain` states the domain and the count. The frame refuses a
//! program that cannot wait at the choice.

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, MAXIMUM_BOUNDED_ITEMS, Operation, Register,
    SELECTED_OBJECTS_CAPTURE, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{choose_domain, operation};

/// The selected card must be the object whose mana value is bound.
/// Commanders use ownership in both zones, even under another player's control.
pub(crate) fn commander_mana_value(
    value: &ir::Expr,
    chosen: u32,
    operation: &ir::Operation,
) -> bool {
    use ir::{Expr, ObjectSet, PlayerRef};
    let Expr::ObjectProperty {
        information: ir::Information::CurrentOrLastKnown,
        object:
            ir::ObjectRef::Result {
                result,
                phase: ir::ObjectPhase::After,
                index: 0,
            },
        property: ir::Property::ManaValue,
    } = value
    else {
        return false;
    };
    let ir::Operation::ChooseObjects {
        player: PlayerRef::AbilityController,
        objects: ObjectSet::Union(zones),
        count: ir::Count::Exactly(Expr::Constant(1)),
        constraints,
    } = operation
    else {
        return false;
    };
    if result.0 != chosen || !constraints.is_empty() {
        return false;
    }
    let [first, second] = zones.as_slice() else {
        return false;
    };
    let zone = |objects: &ObjectSet| {
        let ObjectSet::Zone {
            kind: ir::ObjectKind::Card,
            scope: ir::ZoneScope::Shared(zone),
            filter,
        } = objects
        else {
            return None;
        };
        super::vocabulary::own_commander(filter).then_some(zone.clone())
    };
    matches!(
        (zone(first), zone(second)),
        (
            Some(ir::EventZone::Battlefield),
            Some(ir::EventZone::Command)
        ) | (
            Some(ir::EventZone::Command),
            Some(ir::EventZone::Battlefield)
        )
    )
}

/// The public choice suspends once. Both proposals execute inside
/// the single selected object's iteration, so an empty pool does neither.
pub(super) fn measured_draw(body: &ir::Program) -> Option<super::NodeBody> {
    use vizier_content_magic::draw_life_program::{self, Count};
    let ([ir::Instruction::Effect { result, operation }], value) =
        super::values::bound_draw_and_loss(body)?
    else {
        return None;
    };
    commander_mana_value(value, result.0, operation).then(|| {
        super::NodeBody::from_program(draw_life_program::program(
            Count::CommanderManaValue,
            vizier_rules::ProgramKind::Resolution,
        ))
    })
}

/// Suspend for the chooser's choice of members of `domain` and read the
/// chosen set (rule 608.2d). One program holds one such set.
pub(super) fn select(
    scope: &mut Scope,
    chooser: Register,
    domain: Register,
    maximum: u16,
    required: bool,
) -> Register {
    let count = scope.emitter.constant(i64::from(maximum));
    select_counted(scope, chooser, domain, count, required)
}

/// The same choice with a number that the program computed.
pub(super) fn select_counted(
    scope: &mut Scope,
    chooser: Register,
    domain: Register,
    count: Register,
    required: bool,
) -> Register {
    let mut inputs = vec![chooser, domain, count];
    if !required {
        let require_count = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::ConstBool {
            out: require_count,
            value: false,
        });
        inputs.push(require_count);
    }
    operation::apply(
        scope,
        ActionKind::ObjectSelection,
        inputs,
        MAXIMUM_BOUNDED_ITEMS,
    );
    let chosen = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.capture(CaptureSpec {
        tag: SELECTED_OBJECTS_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    scope.emitter.push(Operation::LoadCapture {
        out: chosen,
        capture_tag: SELECTED_OBJECTS_CAPTURE,
    });
    chosen
}

/// The fields of `Operation::ChooseObjects`.
pub struct Choice<'a> {
    pub player: &'a ir::PlayerRef,
    pub objects: &'a ir::ObjectSet,
    pub count: &'a ir::Count,
    pub constraints: &'a [ir::SelectionConstraint],
}

/// The chooser's choice among the objects: the chosen set, the greatest size
/// that it can have and the set that was offered.
pub(super) fn pick(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    choice: &Choice<'_>,
) -> Lowered<(Register, u16, Register)> {
    let mut constraints = lowering.field("constraints", |lowering| {
        choose_domain::constraints(lowering, choice.constraints)
    })?;
    // A source entering the battlefield can itself be chosen (608.2d).
    // A rider on the move must still lower its own result read. The
    // decision boundary checks the whole program before admission.
    // A loop over players would ask and act one player at a time, but each
    // player chooses before anything happens (rules 101.4 and 608.2e).
    // Only the visits of `ordered_visits` end before the next one starts.
    if !(constraints.at_random || scope.whole_visit && scope.visits(choice.player))
        && matches!(
            choice.player,
            ir::PlayerRef::Bound(_) | ir::PlayerRef::Acting
        )
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("choice by each player of a loop"),
        ));
    }
    let (domain, chooser) = if constraints.at_random {
        // The controller chooses which opponent performs the random draw
        // before the program reads the domain, including an empty domain.
        let player = if choose_domain::an_opponent(choice.player) {
            lowering.field("player", |lowering| {
                super::chosen::one_opponent(lowering, scope, choice.player)
            })?
        } else {
            scope.controller()
        };
        let domain = lowering.field("objects", |lowering| {
            choose_domain::drawn_from(lowering, scope, choice.objects)
        })?;
        (domain, player)
    } else {
        let chooser = lowering.field("player", |lowering| {
            choose_domain::chooser(lowering, scope, choice.player)
        })?;
        let domain = lowering.field("objects", |lowering| {
            choose_domain::candidates(lowering, scope, chooser, choice.objects)
        })?;
        (domain, chooser.register)
    };
    let amount = lowering.field("count", |lowering| {
        choose_domain::counted(
            lowering,
            scope,
            choice.count,
            choice.objects,
            &mut constraints,
        )
    })?;
    let domain = choose_domain::allowed(scope, domain, constraints);
    let chosen = if names_token(lowering, choice) {
        // "That token" of a reflexive ability is one object, which leaves
        // nothing to choose (rule 603.12).
        domain
    } else if constraints.at_random {
        choose_domain::draw_by(lowering, scope, choice.count, domain, amount, chooser)?
    } else if let Some(test) = constraints.test {
        choose_domain::select_tested(lowering, scope, chooser, domain, amount, test)?
    } else {
        select_counted(scope, chooser, domain, amount.register, amount.required)
    };
    Ok((chosen, amount.maximum, domain))
}

/// Whether the choice is of the one token that the reflexive ability names.
fn names_token(lowering: &Lowering, choice: &Choice<'_>) -> bool {
    matches!(choice.objects, ir::ObjectSet::Created(result)
        if super::receipt_value::has_token(lowering, result.0))
        && matches!(
            choice.count,
            ir::Count::AsManyAsCan(ir::Expr::Constant(1))
                | ir::Count::Exactly(ir::Expr::Constant(1))
        )
        && choice.constraints.is_empty()
}

pub fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    choice: &Choice<'_>,
) -> Lowered<()> {
    // The deployed selected-mana-symbol program suspends before resolution.
    // Bind the choice here; reveal and life change validate their own reads.
    if scope.spell_entry()
        && scope.revealed_next
        && matches!(choice.player, ir::PlayerRef::AbilityController)
        && matches!(choice.count, ir::Count::AnyNumber)
        && choice.constraints.is_empty()
        && matches!(
            choice.objects,
            ir::ObjectSet::Zone {
                kind: ir::ObjectKind::Card,
                scope: ir::ZoneScope::Players {
                    zone: ir::EventZone::Hand,
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController)
                },
                filter: ir::ObjectFilter::Any,
            }
        )
        && let Some(result) = scope.result.filter(|result| *result != u32::MAX)
    {
        scope.hand_symbols = Some(super::bindings::HandSymbols::Selected(result));
        return Ok(());
    }
    if lowering.meld.is_some() {
        return super::meld::select(lowering, scope, operation, choice);
    }
    if matches!(choice.objects, ir::ObjectSet::DamageSources(..))
        || (scope.created_replacement_frame.is_some()
            && super::replacement::unblocked_choice_domain(choice.objects))
    {
        return super::replacement::bind_damage_source(
            lowering,
            scope,
            operation,
            choice.player,
            choice.objects,
            choice.count,
            choice.constraints,
        );
    }
    if let Some(choice) = super::reattach::target_choice(scope, choice) {
        scope.target_reattachment = Some(choice);
        return Ok(());
    }
    if choice.constraints.is_empty()
        && let Some(super::reattach::Reattachment::Choosing { damage }) = scope.reattachment
    {
        return super::reattach::select(lowering, scope, operation, choice, damage);
    }
    let (chosen, maximum, offered) = pick(lowering, scope, operation, choice)?;
    if let Some(result) = scope.result {
        // A later permission reads where the chosen cards are.
        match super::play_grant::domain_zone(scope, choice.objects) {
            Some(zone) => scope.card_selections.insert(result, zone),
            None => scope.card_selections.remove(&result),
        };
        scope.selections.insert(result, (chosen, maximum));
        if super::move_results::cards_only(choice.objects) {
            scope.card_choices.insert(result);
        } else {
            scope.card_choices.remove(&result);
        }
        scope.single_hand_choice = (matches!(choice.player, ir::PlayerRef::AbilityController)
            && matches!(choice.count, ir::Count::AsManyAsCan(ir::Expr::Constant(1)))
            && choice.constraints.is_empty()
            && matches!(
                super::objects::controller_hand_filter(choice.objects),
                Some(ir::ObjectFilter::Any)
            ))
        .then_some((result, chosen));
        if matches!(choice.count, ir::Count::AnyNumber) {
            scope.any_number_choices.insert(result);
        } else {
            scope.any_number_choices.remove(&result);
        }
        scope.offered.insert(result, offered);
        if let Some(origin) = super::return_after::origin(scope, choice.objects) {
            scope.selection_origins.insert(result, origin);
        }
        // A chosen card can leave its zone in this resolution, and a later
        // result then names another object (rule 400.7). Only a chosen
        // permanent, such as a created token, is bound for every later
        // instruction.
        if matches!(
            choice.objects,
            ir::ObjectSet::Created(_)
                | ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield)
                        | ir::ZoneScope::Players {
                            zone: ir::EventZone::Battlefield,
                            ..
                        },
                    ..
                }
        ) {
            scope.chosen_results.insert(result);
        }
        let cards = if let ir::ObjectSet::Zone { scope: zones, .. } = choice.objects {
            if let ir::ZoneScope::Shared(zone) = zones {
                super::zone_groups::card_zone_only(zone)
            } else if let ir::ZoneScope::Players { zone, .. } = zones {
                super::zone_groups::card_zone_only(zone)
            } else {
                false
            }
        } else {
            false
        };
        if cards
            || lowering.card_damage_sources
                && matches!(
                    choice.objects,
                    ir::ObjectSet::Damage(ir::DamageSubject::Source)
                )
        {
            scope.card_results.insert(result);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "random_graveyard_tests.rs"]
mod random_graveyard_tests;

#[test]
fn choices_preserve_the_chooser_and_optional_count() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut refused = Vec::new();
    let mut invalid = Vec::new();
    for (kind, text, optional) in [
        (
            "Creature — Drake",
            "When this creature enters, untap up to five lands.",
            true,
        ),
        (
            "Creature — Beast",
            "When this creature enters, return up to two lands you control to their owner's hand.",
            true,
        ),
        (
            "Enchantment",
            "At the beginning of each player's upkeep, that player returns a creature they control to its owner's hand.",
            false,
        ),
        (
            "Enchantment",
            "Whenever a player casts a spell, that player returns a land they control to its owner's hand.",
            false,
        ),
        (
            "Creature — Eldrazi",
            "Whenever this creature attacks, defending player exiles two permanents they control.",
            false,
        ),
        (
            "Instant",
            "Each opponent sacrifices an artifact creature and a nonartifact creature of their choice.",
            false,
        ),
        (
            "Sorcery",
            "Target player sacrifices an artifact and a land of their choice. Node Probe deals 2 damage to that player.",
            false,
        ),
    ] {
        let mut source = super::tests::probe_source(kind, text);
        if kind.starts_with("Creature") {
            source.power = Some("2".into());
            source.toughness = Some("2".into());
        }
        let (path, result) = compiler.compile_with_path(&source, &rules);
        if path != super::CompilePath::Node {
            refused.push((
                text,
                compiler
                    .audit_nodes(&source)
                    .unwrap()
                    .into_iter()
                    .flat_map(|a| a.refusals)
                    .collect::<Vec<_>>(),
            ));
            continue;
        }
        let card = result.unwrap();
        let program = &card.abilities.last().unwrap().program;
        if kind == "Instant" || kind == "Sorcery" {
            let (_, damage) =
                vizier_content_magic::simultaneous_sacrifice::decode(program).unwrap();
            assert_eq!(damage, (kind == "Sorcery").then_some(2));
        } else {
            let (choice, _) =
                vizier_content_magic::public_object_selection::decode(program).unwrap();
            assert_eq!(choice.required, !optional);
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        if let Err(err) = vizier_content_magic::validate_catalog(&catalog, &linked) {
            invalid.push((text, err));
        }
    }
    assert!(
        refused.is_empty() && invalid.is_empty(),
        "{refused:?} {invalid:?}"
    );
}
