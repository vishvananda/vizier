//! A selection from a hand binds original card identities (rules 400.7,
//! 608.2d and 701.8). The action owns the entire decision, including the
//! observation that authorizes it and the move that consumes its result.

use oracle_ir_grammar::model::{
    ir::{
        self, Expr, Instruction, ObjectFilter as Filter, ObjectSet, Operation, PlayerRef, PlayerSet,
    },
    mtg_types::CardType,
};
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation as Op, RegionKind, Register, ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::{movement, operation::apply};
use crate::TargetSpecPredicate;

/// Bind a private event-player hand observation. The final discard action
/// owns the private view and selection in one decision.
pub(super) fn observe_event_hand(
    _lowering: &mut Lowering,
    scope: &mut Scope,
    player: &PlayerRef,
    objects: &ObjectSet,
) -> Option<Lowered<()>> {
    if scope.resolution != Resolution::Triggered
        || scope.subject_role != super::event_subject::Role::CastSpell
        || scope.private_hand_choice.is_some()
        || scope.bindings.announces()
        || !(scope.emitter.body_is_empty() || scope.emitter.empty_optional_body())
        || !matches!(player, PlayerRef::AbilityController)
        || !matches!(
            objects,
            ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    zone: ir::EventZone::Hand,
                    players: PlayerSet::One(PlayerRef::EventSubject)
                },
                kind: ir::ObjectKind::Card,
                filter: Filter::Any,
            }
        )
    {
        return None;
    }
    let result = scope.result.filter(|id| *id != u32::MAX)?;
    let spell = scope.emitter.parameter(ValueType::Object);
    // The deployed cast-event procedure supplies the observed spell and its
    // controller; this is the same operand contract used by the runtime.
    scope.controller();
    let owner = scope.emitter.register(ValueType::Player);
    scope.emitter.require(Capability::ControllerQuery);
    scope.emitter.push(Op::Query {
        out: owner,
        kind: vizier_rules::QueryKind::Controller,
        inputs: vec![spell],
    });
    scope.private_hand_choice =
        Some(super::bindings::PrivateHandChoice::Observed { result, owner });
    Some(Ok(()))
}

pub(super) fn choose_event_hand(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &Operation,
) -> Lowered<()> {
    use super::bindings::PrivateHandChoice;
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("private hand choice"),
        )
    };
    let Some(PrivateHandChoice::Observed {
        result: observed,
        owner,
    }) = scope.private_hand_choice
    else {
        return Err(invalid(lowering));
    };
    let Operation::ChooseObjects {
        player: PlayerRef::AbilityController,
        objects:
            ObjectSet::Matching {
                objects,
                filter: Filter::OwnedBy(PlayerSet::One(PlayerRef::EventSubject)),
            },
        count: ir::Count::AsManyAsCan(Expr::Constant(1)),
        constraints,
    } = operation
    else {
        return Err(invalid(lowering));
    };
    if !constraints.is_empty()
        || !matches!(objects.as_ref(), ObjectSet::InZone { objects, zone: ir::EventZone::Hand } if matches!(objects.as_ref(), ObjectSet::Observed(id) if id.0 == observed))
    {
        return Err(invalid(lowering));
    }
    let result = scope
        .result
        .filter(|id| *id != u32::MAX && *id != observed)
        .ok_or_else(|| invalid(lowering))?;
    scope.private_hand_choice = Some(PrivateHandChoice::Selected { result, owner });
    Ok(())
}

pub(super) fn discard_event_hand(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &Operation,
    objects: &ObjectSet,
) -> Lowered<()> {
    use super::bindings::PrivateHandChoice;
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("private hand discard"),
        )
    };
    let Some(PrivateHandChoice::Selected { result, owner }) = scope.private_hand_choice else {
        return Err(invalid(lowering));
    };
    if !scope.final_step || !matches!(objects, ObjectSet::Selected(id) if id.0 == result) {
        return Err(invalid(lowering));
    }
    scope.private_hand_choice = None;
    let chooser = scope.controller();
    apply(
        scope,
        ActionKind::DiscardChosen,
        vec![owner, chooser],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

struct Selection<'a> {
    result: u32,
    chooser: &'a PlayerRef,
    pool: &'a ObjectSet,
    count: &'a Expr,
}

impl<'a> Selection<'a> {
    fn read(step: &'a Instruction, consumed: &ObjectSet) -> Option<Self> {
        let Instruction::Effect {
            operation:
                Operation::ChooseObjects {
                    player,
                    objects,
                    count: ir::Count::AsManyAsCan(count),
                    constraints,
                },
            result,
        } = step
        else {
            return None;
        };
        if !constraints.is_empty()
            || result.0 == u32::MAX
            || !matches!(consumed, ObjectSet::Selected(id) if id.0 == result.0)
        {
            return None;
        }
        Some(Self {
            result: result.0,
            chooser: player,
            pool: objects,
            count,
        })
    }

    fn observed(&self, observation: u32) -> Option<&Filter> {
        let ObjectSet::Matching { objects, filter } = self.pool else {
            return None;
        };
        let ObjectSet::InZone {
            objects,
            zone: ir::EventZone::Hand,
        } = objects.as_ref()
        else {
            return None;
        };
        (observation != u32::MAX
            && observation != self.result
            && matches!(objects.as_ref(), ObjectSet::Observed(id) if id.0 == observation))
        .then_some(filter)
    }
}

fn hand(objects: &ObjectSet) -> Option<(&PlayerRef, &Filter)> {
    let ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players: PlayerSet::One(owner),
                zone: ir::EventZone::Hand,
            },
        kind: ir::ObjectKind::Card,
        filter,
    } = objects
    else {
        return None;
    };
    Some((owner, filter))
}

/// The current random-hand procedure supports one ordered public reveal and
/// chance discard of a creature from the same player's complete hand. The
/// selection binding must be the one consumed by the discard.
pub(super) fn in_order(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &Operation,
    operations: &[Operation],
) -> Lowered<()> {
    // "Reveals X cards at random, then discards all cards with that name
    // revealed this way": the reveal holds its cards, and the discard reads
    // them as of two instructions.
    if let [
        first @ Operation::RevealFromHand {
            at_random: true, ..
        },
        second @ Operation::DiscardObjects { .. },
    ] = operations
    {
        super::operation::lower_operation(lowering, scope, first)?;
        return super::operation::lower_operation(lowering, scope, second);
    }
    let operands = || {
        let [
            Operation::Reveal { objects: revealed },
            Operation::WithSelections { steps, action },
        ] = operations
        else {
            return None;
        };
        let [
            ir::SelectionStep {
                binding,
                chooser: ir::SelectionChooser::Chance,
                count: ir::Count::AsManyAsCan(Expr::Constant(1)),
                constraints,
                objects:
                    ObjectSet::Matching {
                        objects,
                        filter: Filter::CardType(CardType::Creature),
                    },
            },
        ] = steps.as_slice()
        else {
            return None;
        };
        if !constraints.is_empty()
            || !matches!(action.as_ref(), Operation::DiscardObjects { objects: ObjectSet::Prepared(id) } if id.0 == binding.0)
        {
            return None;
        }
        let (revealed_owner, revealed_filter) = hand(revealed)?;
        let (selected_owner, selected_filter) = hand(objects)?;
        if !matches!(revealed_filter, Filter::Any) || !matches!(selected_filter, Filter::Any) {
            return None;
        }
        Some((revealed_owner, selected_owner))
    };
    let (revealed_owner, selected_owner) = operands().ok_or_else(|| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("a reveal of filtered cards before a random discard"),
        )
    })?;
    let revealed = lowering.field("revealed owner", |lowering| {
        super::players::lower_player(lowering, scope, revealed_owner)
    })?;
    let selected = lowering.field("selected owner", |lowering| {
        super::players::lower_player(lowering, scope, selected_owner)
    })?;
    if revealed != selected {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("same hand owner"),
        ));
    }
    let mode = scope.emitter.constant(i64::from(
        vizier_rules::RandomHandProcedureKind::RevealAndDiscardRandomCreature.tag(),
    ));
    apply(
        scope,
        ActionKind::RandomHandProcedure,
        vec![revealed, mode],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

fn target(player: &PlayerRef) -> bool {
    matches!(
        player,
        PlayerRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    )
}

fn nonland(filter: &Filter) -> bool {
    matches!(filter, Filter::Not(inner) if matches!(inner.as_ref(), Filter::CardType(CardType::Land)))
}

fn owned(filter: &Filter) -> bool {
    matches!(filter, Filter::OwnedBy(PlayerSet::One(owner)) if target(owner))
}

fn bounded(expr: &Expr) -> Option<u16> {
    let Expr::Constant(n) = expr else { return None };
    u16::try_from(*n)
        .ok()
        .filter(|n| (1..=MAXIMUM_BOUNDED_ITEMS).contains(n))
}

fn hand_entry(body: &ir::Program) -> Option<(&Filter, &ir::MovementDestination)> {
    let [
        choose,
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects,
                    destination,
                    qualifiers,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let selection = Selection::read(choose, objects)?;
    let (PlayerRef::AbilityController, filter) = hand(selection.pool)? else {
        return None;
    };
    if !matches!(selection.chooser, PlayerRef::AbilityController)
        || !matches!(selection.count, Expr::Constant(1))
        || !qualifiers.is_empty()
    {
        return None;
    }
    Some((filter, destination))
}

fn ordinary_arrival(destination: &ir::MovementDestination) -> Option<()> {
    let ir::MovementDestination::Battlefield {
        controller: ir::EntryController::Player(PlayerRef::AbilityController),
        arrival:
            ir::BattlefieldArrival {
                controller: None,
                tapped: false,
                counters,
                states,
            },
    } = destination
    else {
        return None;
    };
    if !states.is_empty() || !counters.is_empty() {
        return None;
    }
    Some(())
}

fn select_for_entry(scope: &mut Scope, player: Register, mask: u8) {
    let hand = movement::resolve_region(scope, RegionKind::Hand, Some(player));
    let battlefield = movement::resolve_region(scope, RegionKind::Battlefield, None);
    let mask = scope.emitter.constant(i64::from(mask));
    apply(
        scope,
        ActionKind::RegionCardSelection,
        vec![player, hand, battlefield, mask],
        MAXIMUM_BOUNDED_ITEMS,
    );
}

/// The two optional hand entries that the separate choice and move do not
/// lower. A card that enters attacking needs the defender that the attack
/// locked (508.4). An Aura card needs a host, which only the engine's region
/// selection asks for (303.4f).
pub(super) fn entry(
    defender: bool,
    activated: bool,
    program: &ir::Program,
) -> Option<super::frame::NodeBody> {
    use super::frame::NodeBody;
    use crate::{PermanentType, TriggerPlayer::AbilityController};
    let [
        Instruction::Optional {
            decider: PlayerRef::AbilityController,
            body,
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let (filter, destination) = hand_entry(body)?;
    if defender && super::craft_vocabulary::enters_tapped_attacking(destination) {
        let Filter::AllOf(parts) = filter else {
            return None;
        };
        let ([
            Filter::CardType(CardType::Creature),
            Filter::Subtype(subtype),
        ]
        | [
            Filter::Subtype(subtype),
            Filter::CardType(CardType::Creature),
        ]) = parts.as_slice()
        else {
            return None;
        };
        let subtype = super::vocabulary::creature_type_name(subtype)?;
        let program = vizier_content_magic::chosen_attacking_program::program();
        return Some(NodeBody {
            event_player: Some(program.parameters[1]),
            object_choice: Some(Box::new(crate::ResolutionObjectChoiceSpec {
                predicate: TargetSpecPredicate::ZoneCards {
                    zone: crate::AbilityZone::Hand,
                    card_types: vec![PermanentType::Creature],
                    required_supertypes: Vec::new(),
                    required_subtypes: vec![subtype.to_owned()],
                },
                source_player: AbilityController,
                chooser: AbilityController,
                minimum: 0,
                maximum: 1,
                reveal: true,
            })),
            ..NodeBody::from_program(program)
        });
    }
    ordinary_arrival(destination)?;
    // Keep subtype-qualified choices on their existing object predicate.
    // A card type alone can use the same private hand selection action
    // for activated and triggered abilities (CR 608.2d).
    if activated && !matches!(filter, Filter::CardType(_)) {
        let Filter::AllOf(filters) = filter else {
            return None;
        };
        let ([Filter::Subtype(subtype), Filter::AnyOf(types)]
        | [Filter::AnyOf(types), Filter::Subtype(subtype)]) = filters.as_slice()
        else {
            return None;
        };
        if !super::scoped::permanent_card_union(types) {
            return None;
        }
        let predicate = TargetSpecPredicate::ZonePermanentCards {
            zone: crate::AbilityZone::Hand,
            required_subtypes: vec![super::vocabulary::permanent_subtype_name(subtype)?.to_owned()],
        };
        let program = crate::compiler_ordered_zones::selected_region_program(
            RegionKind::Hand,
            crate::ZoneMoveDestination::SourceControllerBattlefield,
            None,
        )?;
        return Some(NodeBody {
            object_choice: Some(Box::new(crate::ResolutionObjectChoiceSpec {
                predicate,
                source_player: AbilityController,
                chooser: AbilityController,
                minimum: 0,
                maximum: 1,
                reveal: true,
            })),
            ..NodeBody::from_program(program)
        });
    }
    let types = if let Filter::AnyOf(kinds) = filter
        && super::scoped::permanent_card_union(kinds)
    {
        PermanentType::ALL.to_vec()
    } else if let Filter::CardType(kind) = filter
        && !matches!(
            kind,
            CardType::Artifact | CardType::Creature | CardType::Land | CardType::Planeswalker
        )
    {
        vec![super::vocabulary::permanent_type(kind)?]
    } else {
        return None;
    };
    let mask = types
        .iter()
        .fold(0_u8, |mask, kind| mask | kind.runtime_bit());
    let mut scope = Scope::default();
    let player = scope.controller();
    select_for_entry(&mut scope, player, mask);
    let kind = if activated {
        vizier_rules::ProgramKind::Resolution
    } else {
        vizier_rules::ProgramKind::TriggerResolution
    };
    Some(NodeBody::from_program(scope.emitter.finish(kind)))
}

/// Only called at the root of an ability after the announcement has
/// established which player a target slot denotes.
pub(super) fn lower(
    scope: &mut Scope,
    targets: &[crate::TargetSpec],
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let steps = body.instructions.as_slice();
    if let [
        prefix @ ..,
        choose,
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects,
                    destination:
                        ir::MovementDestination::Library {
                            position: ir::LibraryPosition::Top,
                            order: ir::MovementOrder::DestinationDefault,
                            arrival,
                        },
                    qualifiers,
                },
            ..
        },
    ] = steps
        && qualifiers.is_empty()
        && arrival.states.is_empty()
        && arrival.counters.is_empty()
    {
        let selection = Selection::read(choose, objects)?;
        topdeck(scope, prefix, &selection)?;
        return Some(Ok(()));
    }
    if targets.is_empty()
        && (scope.resolution == Resolution::Activated
            || scope.resolution == Resolution::Triggered && scope.attached_graveyard_event)
    {
        drawn_cards(scope, steps)?;
        return Some(Ok(()));
    }
    let [spec] = targets else { return None };
    if !scope.bindings.single_player_target() {
        return None;
    }
    let player = scope.bindings.sole_target(0)?.register;
    // A look or a reveal gives an ordinary card set, which the general choice
    // reads. A discard from a privately seen hand keeps its action: only that
    // action asks the owner where a replaced discard goes (rule 614.1), and
    // for an optional one the general offer holds no register for the hand.
    let [
        Instruction::Effect {
            operation:
                Operation::LookAt {
                    objects: pool,
                    player: PlayerRef::AbilityController,
                },
            result,
        },
        rest @ ..,
    ] = steps
    else {
        return None;
    };
    let (owner, Filter::Any) = hand(pool)? else {
        return None;
    };
    if !target(owner) {
        return None;
    }
    if scope.source_entry
        && scope.resolution == Resolution::Triggered
        && spec.predicate == TargetSpecPredicate::Player
        && let [
            Instruction::Optional {
                decider: PlayerRef::AbilityController,
                body,
            },
        ] = rest
        && let [
            choose,
            Instruction::Effect {
                operation: Operation::DiscardObjects { objects },
                ..
            },
        ] = body.instructions.as_slice()
    {
        let selection = Selection::read(choose, objects)?;
        let Filter::AllOf(parts) = selection.observed(result.0)? else {
            return None;
        };
        let [a, b] = parts.as_slice() else {
            return None;
        };
        if !matches!(selection.chooser, PlayerRef::AbilityController)
            || !matches!(selection.count, Expr::Constant(1))
            || !(owned(a) && nonland(b) || owned(b) && nonland(a))
        {
            return None;
        }
        let chooser = scope.controller();
        let count = scope.emitter.constant(1);
        apply(
            scope,
            ActionKind::TargetHandOptionalNonlandDiscardByChooser,
            vec![player, chooser, count],
            1,
        );
        return Some(Ok(()));
    }
    let [
        choose,
        Instruction::Effect {
            operation: Operation::DiscardObjects { objects },
            ..
        },
    ] = rest
    else {
        return None;
    };
    let selection = Selection::read(choose, objects)?;
    if !matches!(selection.chooser, PlayerRef::AbilityController)
        || !owned(selection.observed(result.0)?)
        || scope.resolution != Resolution::Spell
    {
        return None;
    }
    let count = if matches!(selection.count, Expr::AnnouncedX) && scope.variable_x {
        None
    } else {
        Some(bounded(selection.count)?)
    };
    let chooser = scope.controller();
    let count = match count {
        None => scope.announced_x()?,
        Some(n) => scope.emitter.constant(i64::from(n)),
    };
    apply(
        scope,
        ActionKind::TargetHandDiscardByChooser,
        vec![player, chooser, count],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Some(Ok(()))
}

/// A draw receipt identifies only the cards that reached hand. Neither a
/// pre-existing card nor a card moved in place of a draw can be chosen.
fn drawn_cards(scope: &mut Scope, steps: &[Instruction]) -> Option<()> {
    let [
        Instruction::Effect {
            operation:
                Operation::Draw {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount,
                },
            result,
        },
        second,
        last,
    ] = steps
    else {
        return None;
    };
    if result.0 == u32::MAX {
        return None;
    }
    let count = bounded(amount)?;
    let drawn = |pool: &ObjectSet| matches!(pool, ObjectSet::Transition { result: receipt, phase: ir::ObjectPhase::After } if receipt.0 == result.0);
    if let Instruction::Effect {
        operation: Operation::DiscardObjects { objects },
        ..
    } = last
    {
        let choice = Selection::read(second, objects)?;
        let ObjectSet::InZone {
            objects,
            zone: ir::EventZone::Hand,
        } = choice.pool
        else {
            return None;
        };
        if choice.result == result.0
            || !matches!(choice.chooser, PlayerRef::AbilityController)
            || !drawn(objects)
        {
            return None;
        }
        super::sequence::emit_draw_then_discard(scope, count, bounded(choice.count)?, true);
        return Some(());
    }
    // The separate public reveal procedure has only an activated frame.
    if scope.resolution != Resolution::Activated {
        return None;
    }
    let Instruction::Effect {
        operation: Operation::Reveal { objects: shown },
        ..
    } = second
    else {
        return None;
    };
    let Instruction::If {
        condition: ir::Condition::Not(test),
        then,
        otherwise,
    } = last
    else {
        return None;
    };
    let ir::Condition::Compare {
        left: Expr::CountObjects(matches),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = test.as_ref()
    else {
        return None;
    };
    let ObjectSet::Matching {
        objects: tested,
        filter: Filter::CardType(CardType::Land),
    } = matches.as_ref()
    else {
        return None;
    };
    let [
        Instruction::Effect {
            operation: Operation::DiscardObjects { objects: discarded },
            ..
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    if count != 1
        || !otherwise.instructions.is_empty()
        || !drawn(shown)
        || !drawn(tested)
        || !drawn(discarded)
    {
        return None;
    }
    let player = scope.controller();
    let mask = scope
        .emitter
        .constant(i64::from(crate::PermanentType::Land.runtime_bit()));
    apply(
        scope,
        ActionKind::DrawRevealDiscardUnlessCardTypes,
        vec![player, mask],
        1,
    );
    Some(())
}

fn topdeck(scope: &mut Scope, prefix: &[Instruction], selection: &Selection<'_>) -> Option<()> {
    let (owner, Filter::Any) = hand(selection.pool)? else {
        return None;
    };
    let count = bounded(selection.count)?;
    match prefix {
        [
            Instruction::Effect {
                operation:
                    Operation::Draw {
                        players: PlayerSet::One(PlayerRef::AbilityController),
                        amount,
                    },
                ..
            },
        ] if matches!(scope.resolution, Resolution::Spell | Resolution::Activated)
            && !scope.bindings.announces()
            && matches!(
                (owner, selection.chooser),
                (PlayerRef::AbilityController, PlayerRef::AbilityController)
            ) =>
        {
            let draw = bounded(amount)?;
            let player = scope.controller();
            let draw = scope.emitter.constant(i64::from(draw));
            let put = scope.emitter.constant(i64::from(count));
            apply(
                scope,
                ActionKind::LibraryTopChoiceAfterDraw,
                vec![player, draw, put],
                MAXIMUM_BOUNDED_ITEMS,
            );
        }
        [] if scope.resolution == Resolution::Spell
            && scope.bindings.single_player_target()
            && target(owner)
            && target(selection.chooser) =>
        {
            let player = scope.bindings.sole_target(0)?.register;
            scope.ability();
            let hand = movement::resolve_region(scope, RegionKind::Hand, Some(player));
            let library = movement::resolve_region(scope, RegionKind::Library, Some(player));
            let n = scope.emitter.constant(i64::from(count));
            apply(
                scope,
                ActionKind::OrderRegionCardsIntoRegion,
                vec![player, hand, library, n],
                count,
            );
        }
        _ => return None,
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::{CompilePath, tests::probe_source};

    const REVEAL: &str = "Target opponent reveals their hand. You choose a nonland card from it. That player discards that card.";

    fn admit_hand_choice(kind: &str, text: &str) {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let mut source = probe_source(kind, text);
        if text.contains("choose X") {
            source.mana_cost = Some("{X}{3}{B}".into());
        }
        if kind == "Creature" {
            source.power = Some("1".into());
            source.toughness = Some("1".into());
        }
        let (path, current) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&source)
        );
        let current = current.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&current)).unwrap();
        let catalog = crate::build_catalog(vec![current], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn topdeck_after_the_draw_uses_the_updated_hand() {
        admit_hand_choice(
            "Instant",
            "Draw three cards, then put two cards from your hand on top of your library in any order.",
        );
        admit_hand_choice(
            "Creature",
            "{T}: Draw two cards, then put a card from your hand on top of your library.",
        );
    }

    #[test]
    fn discard_consumes_the_draw_receipt() {
        admit_hand_choice(
            "Creature",
            "{T}: Draw a card and reveal it. If it isn't a land card, discard it.",
        );
        admit_hand_choice(
            "Creature",
            "{T}, Discard a black card: Draw two cards, then discard one of them.",
        );
    }

    #[test]
    fn host_death_discard_uses_only_the_controller_draw_receipt() {
        let text = "Enchant creature\nWhen enchanted creature dies, draw three cards, then discard one of them.";
        admit_hand_choice("Enchantment — Aura", text);
        let source = probe_source("Enchantment — Aura", text);
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (_, compiled) = grammar.compile_with_path(&source, &rules);
        let program = &compiled.unwrap().abilities[1].program;
        assert_eq!(program.kind, vizier_rules::ProgramKind::TriggerResolution);
        assert!(matches!(
            program.operations.as_slice(),
            [
                Op::Capture { capture_tag: 0, value: controller },
                Op::ConstInt { value: 3, out: draw },
                Op::ConstInt { value: 1, out: discard },
                Op::ConstBool { value: true, out: receipt },
                Op::ApplyAction {
                    kind: ActionKind::DrawThenDiscardChosen,
                    inputs,
                    ..
                },
                Op::Return,
            ] if inputs.as_slice() == [*controller, *draw, *discard, *receipt]
                && program.parameters == [*controller]
                && controller.value_type == ValueType::Player
        ));
    }

    #[test]
    fn target_chooses_its_own_hand_order() {
        admit_hand_choice(
            "Sorcery",
            "Target player chooses three cards from their hand and puts them on top of their library in any order.",
        );
    }

    /// The one action looks, asks the choice and discards, so the owner of
    /// the hand is still asked where a replaced discard goes.
    #[test]
    fn choosing_privately_binds_announcement_x() {
        let text = "Look at target player's hand and choose X cards from it. That player discards those cards.";
        admit_hand_choice("Sorcery", text);
        let rules = crate::default_ruleset().unwrap();
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let mut source = probe_source("Sorcery", text);
        source.mana_cost = Some("{X}{3}{B}".into());
        let (path, result) = grammar.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let program = result.unwrap().abilities[0].program.clone();
        let effects = program
            .operations
            .iter()
            .filter(|op| {
                matches!(
                    op,
                    Op::ApplyAction { .. } | Op::ProposeEvent { .. } | Op::ForEach { .. }
                )
            })
            .collect::<Vec<_>>();
        let [
            Op::ApplyAction {
                kind: ActionKind::TargetHandDiscardByChooser,
                inputs,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
                ..
            },
        ] = effects.as_slice()
        else {
            panic!("{:?}", program.operations);
        };
        // The target's hand, the controller as chooser and the announced X.
        assert_eq!(
            inputs
                .iter()
                .map(|input| input.value_type)
                .collect::<Vec<_>>(),
            [ValueType::Player, ValueType::Player, ValueType::Int]
        );
        assert_ne!(inputs[0], inputs[1]);
        assert!(program.parameters.contains(&inputs[2]));
    }

    #[test]
    fn entire_hand_revealed_before_type_filter() {
        admit_hand_choice(
            "Sorcery",
            "Target player reveals their hand and discards all nonland cards.",
        );
    }

    #[test]
    fn reveal_choice_distinguishes_controller_and_target() {
        admit_hand_choice("Sorcery", REVEAL);
        admit_hand_choice(
            "Creature",
            &format!(
                "When this creature enters, target opponent{}",
                &REVEAL["Target opponent".len()..]
            ),
        );
        admit_hand_choice(
            "Creature",
            &format!(
                "{{1}}{{B}}, {{T}}, Sacrifice this creature: {REVEAL} Activate only as a sorcery."
            ),
        );
    }

    #[test]
    fn reveal_choice_resumes_its_followup_once() {
        admit_hand_choice(
            "Sorcery",
            &format!(
                "{REVEAL}\nSurveil 1. (Look at the top card of your library. You may put it into your graveyard.)"
            ),
        );
        admit_hand_choice(
            "Sorcery",
            &format!(
                "{REVEAL}\nAmass Orcs 2. (Put two +1/+1 counters on an Army you control. It's also an Orc. If you don't control an Army, create a 0/0 black Orc Army creature token first.)"
            ),
        );
    }

    #[test]
    fn original_identities_must_still_be_in_hand() {
        let pool = ObjectSet::Matching {
            objects: Box::new(ObjectSet::InZone {
                objects: Box::new(ObjectSet::Observed(ir::ResultId(2))),
                zone: ir::EventZone::Hand,
            }),
            filter: Filter::Any,
        };
        let step = Instruction::Effect {
            result: ir::ResultId(7),
            operation: Operation::ChooseObjects {
                player: PlayerRef::AbilityController,
                objects: pool,
                count: ir::Count::AsManyAsCan(Expr::Constant(1)),
                constraints: Vec::new(),
            },
        };
        let selected = ObjectSet::Selected(ir::ResultId(7));
        let choice = Selection::read(&step, &selected).unwrap();
        assert!(choice.observed(2).is_some());
        assert!(choice.observed(1).is_none());
        assert!(Selection::read(&step, &ObjectSet::Selected(ir::ResultId(2))).is_none());
        assert!(Selection::read(&step, &ObjectSet::Observed(ir::ResultId(7))).is_none());
    }
}

#[cfg(test)]
mod random_hand_tests {
    use super::*;
    use crate::oracle_node::{CompilePath, tests::probe_source};
    use serde_json::{Value, json};

    fn operation() -> Value {
        let hand = json!({"kind":"Zone","args":{
            "kind":"Card", "filter":{"kind":"Any"},
            "scope":{"Players":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"zone":"Hand"}}
        }});
        json!({"kind":"InOrder","args":[
            {"kind":"Reveal","args":{"objects":hand}},
            {"kind":"WithSelections","args":{
                "steps":[{"binding":4,"chooser":"Chance","constraints":[],
                    "count":{"AsManyAsCan":{"kind":"Constant","args":1}},
                    "objects":{"kind":"Matching","args":{"filter":{"kind":"CardType","args":"Creature"},"objects":hand}}}],
                "action":{"kind":"DiscardObjects","args":{"objects":{"kind":"Prepared","args":4}}}
            }}
        ]})
    }

    fn lower(value: Value) -> Lowered<()> {
        let operation: Operation = serde_json::from_value(value).unwrap();
        if let Operation::InOrder(operations) = &operation {
            in_order(
                &mut Lowering::default(),
                &mut Scope::default(),
                &operation,
                operations,
            )
        } else {
            panic!("expected InOrder")
        }
    }

    #[test]
    fn random_hand_ordered_operands_refuse_mismatched_subject_zone_and_domain() {
        assert!(lower(operation()).is_ok());
        let mut cases = Vec::new();
        let mut value = operation();
        value["args"][1]["args"]["steps"][0]["objects"]["args"]["objects"]["args"]["scope"]["Players"]
            ["players"]["args"] = json!({"kind":"Active"});
        cases.push(value);
        let mut value = operation();
        value["args"][1]["args"]["steps"][0]["objects"]["args"]["objects"]["args"]["scope"]["Players"]
            ["zone"] = json!("Graveyard");
        cases.push(value);
        let mut value = operation();
        value["args"][0]["args"]["objects"]["args"]["filter"] =
            json!({"kind":"CardType","args":"Creature"});
        cases.push(value);
        let mut value = operation();
        value["args"][1]["args"]["steps"][0]["objects"]["args"]["filter"] =
            json!({"kind":"CardType","args":"Land"});
        cases.push(value);
        let mut value = operation();
        value["args"][1]["args"]["action"]["args"]["objects"]["args"] = json!(5);
        cases.push(value);
        let mut value = operation();
        value["args"][1]["args"]["steps"][0]["chooser"] =
            json!({"Players":{"kind":"One","args":{"kind":"AbilityController"}}});
        cases.push(value);
        let mut value = operation();
        value["args"][1]["args"]["steps"][0]["count"]["AsManyAsCan"]["args"] = json!(2);
        cases.push(value);
        let mut value = operation();
        value["args"].as_array_mut().unwrap().reverse();
        cases.push(value);
        for value in cases {
            assert!(lower(value).is_err());
        }
    }

    #[test]
    fn random_hand_ordered_program_and_metadata_match_legacy() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let mut source = probe_source(
            "Creature — Human Minion",
            "{B}{B}{B}, {T}: Target opponent reveals their hand and discards a creature card at random. Activate only during your turn.",
        );
        source.power = Some("2".into());
        source.toughness = Some("1".into());
        let (path, node) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let node = node.unwrap();
        assert!(node.abilities[0].spec.effects.is_empty());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[cfg(test)]
mod event_hand_tests {
    use super::*;
    use crate::oracle_node::{
        CompilePath,
        bindings::{Bindings, Resolution, Scope},
        body,
        context::Lowering,
    };

    fn body_value() -> serde_json::Value {
        serde_json::json!({"instructions":[
            {"kind":"Effect","args":{"result":1,"operation":{"kind":"LookAt","args":{"player":{"kind":"AbilityController"},"objects":{"kind":"Zone","args":{"scope":{"Players":{"players":{"kind":"One","args":{"kind":"EventSubject"}},"zone":"Hand"}},"kind":"Card","filter":{"kind":"Any"}}}}}}},
            {"kind":"Effect","args":{"result":2,"operation":{"kind":"ChooseObjects","args":{"player":{"kind":"AbilityController"},"count":{"AsManyAsCan":{"kind":"Constant","args":1}},"constraints":[],"objects":{"kind":"Matching","args":{"objects":{"kind":"InZone","args":{"zone":"Hand","objects":{"kind":"Observed","args":1}}},"filter":{"kind":"OwnedBy","args":{"kind":"One","args":{"kind":"EventSubject"}}}}}}}}},
            {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"DiscardObjects","args":{"objects":{"kind":"Selected","args":2}}}}}
        ]})
    }

    fn lower(value: serde_json::Value) -> Result<vizier_rules::Program, ()> {
        let program: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            bindings: Bindings::with_source(),
            subject_role: super::super::event_subject::Role::CastSpell,
            ..Scope::default()
        };
        body::lower_program(&mut Lowering::default(), &mut scope, &program).map_err(|_| ())?;
        Ok(scope
            .emitter
            .finish(vizier_rules::ProgramKind::TriggerResolution))
    }

    #[test]
    fn event_hand_bindings_check_owner_zone_and_receipts() {
        let program = lower(body_value()).unwrap();
        assert!(matches!(program.operations.as_slice(), [
            Op::Query { out: owner, kind: vizier_rules::QueryKind::Controller, inputs: spell },
            Op::ApplyAction { kind: ActionKind::DiscardChosen, inputs, continuation_slot: Some(0), .. },
            Op::Return,
        ] if matches!(program.parameters.as_slice(), [event, chooser] if spell.as_slice() == [*event] && inputs.as_slice() == [*owner, *chooser])));
        for (path, replacement) in [
            (
                "/instructions/0/args/operation/args/objects/args/scope/Players/zone",
                serde_json::json!("Graveyard"),
            ),
            (
                "/instructions/1/args/operation/args/objects/args/objects/args/objects/args",
                serde_json::json!(9),
            ),
            (
                "/instructions/1/args/operation/args/objects/args/filter/args/args/kind",
                serde_json::json!("AbilityController"),
            ),
            (
                "/instructions/2/args/operation/args/objects/args",
                serde_json::json!(8),
            ),
        ] {
            let mut value = body_value();
            *value.pointer_mut(path).unwrap() = replacement;
            assert!(lower(value).is_err(), "accepted {path}");
        }
    }

    #[test]
    fn sigil_normal_compilation_and_catalog() {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"98388eba-31ab-4302-be9e-ea67ea2b8c1a", "name":"Leshrac's Sigil", "layout":"normal",
            "mana_cost":"{B}{B}", "type_line":"Enchantment", "colors":["B"],
            "oracle_text":"Whenever an opponent casts a green spell, you may pay {B}{B}. If you do, look at that player's hand and choose a card from it. The player discards that card.\n{B}{B}: Return this enchantment to its owner's hand."
        })).unwrap();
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
        assert_eq!(card.abilities[0].program, lower(body_value()).unwrap());
        assert!(
            card.abilities[0]
                .spec
                .trigger
                .as_ref()
                .unwrap()
                .resolution_payment
                .is_some()
        );
        assert!(card.abilities[1].spec.activation.is_some());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
