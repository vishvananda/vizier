//! A public, non-targeted recipient (CR 608.2d). The player is fixed
//! before the decision. A singleton names that planeswalker, and the empty
//! set names its controller. With no candidates only the player is possible.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::public_object_selection::RECIPIENT_PLAYER;
use vizier_rules::{Capability, DecisionKind, Operation, ProposalKind, SelectorKind, ValueType};

use super::bindings::{EventPlayer, Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::{
    choose, choose_domain, chosen, listed_choice, object_refs, objects, players, receipt, values,
};

fn domain(options: &[ir::Operand]) -> Option<(&ir::PlayerRef, &ir::ObjectSet)> {
    use ir::ObjectFilter::{CardType as Type, ControlledBy};

    let [ir::Operand::Recipients(ir::Recipients::Union(parts))] = options else {
        return None;
    };
    let ([
        ir::Recipients::Players(ir::PlayerSet::One(player)),
        ir::Recipients::Objects(objects),
    ]
    | [
        ir::Recipients::Objects(objects),
        ir::Recipients::Players(ir::PlayerSet::One(player)),
    ]) = parts.as_slice()
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    let ([
        Type(CardType::Planeswalker),
        ControlledBy(ir::PlayerSet::One(controller)),
    ]
    | [
        ControlledBy(ir::PlayerSet::One(controller)),
        Type(CardType::Planeswalker),
    ]) = filters.as_slice()
    else {
        return None;
    };
    matches!(
        (player, controller),
        (ir::PlayerRef::Chosen, ir::PlayerRef::Chosen)
            | (ir::PlayerRef::EventSubject, ir::PlayerRef::EventSubject)
    )
    .then_some((player, objects))
}

/// A completed random draw supplies one public player. A step supplies its
/// player at observation, even if the Aura later moves (CR 113.7a).
fn bound_player(scope: &Scope, player: &ir::PlayerRef) -> bool {
    if matches!(player, ir::PlayerRef::EventSubject) {
        return matches!(scope.event_player, EventPlayer::TurnPlayer)
            && scope.emitter.body_is_empty();
    }
    if !matches!(player, ir::PlayerRef::Chosen) {
        return false;
    }
    let mut prefix = scope.emitter.effects();
    matches!(
        (prefix.next(), prefix.next(), prefix.next()),
        (
            Some(Operation::Select {
                out: options,
                selector: SelectorKind::OpponentChoiceOptions,
                inputs,
                ..
            }),
            Some(Operation::Choose {
                out,
                options: offered,
                kind: DecisionKind::PlayerAtRandom,
                ..
            }),
            None,
        ) if options == offered && inputs.is_empty() && Some(*out) == scope.resolution_player
    )
}

pub(super) fn bind(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    choosers: &ir::PlayerSet,
    terms: &ir::ChoiceTerms,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("recipient choice domain or continuation"),
        )
    };
    let Some((player, objects)) = domain(&terms.options) else {
        return Err(refuse(lowering));
    };
    if scope.resolution != Resolution::Triggered
        || scope.extent != Extent::Step
        || scope.final_step
        || scope.bindings.announces()
        || !chosen::can_ask(lowering, scope)
        || !chosen::public_controller(choosers, terms)
        || !chosen::exactly(terms, 1)
        || terms.ordered
        || !scope.emitter.at_root()
        || scope.unread_choice.is_some()
        || !scope.emitter.capture_available(RECIPIENT_PLAYER.tag)
        || !scope
            .emitter
            .capture_available(vizier_rules::SELECTED_OBJECTS_CAPTURE)
        || !bound_player(scope, player)
    {
        return Err(refuse(lowering));
    }
    let chooser = choose_domain::controlling(scope);
    let recipient = players::lower_player(lowering, scope, player)?;
    let candidates = choose_domain::candidates(lowering, scope, chooser, objects)?;
    // Keep the player register live across suspension. A staged resume
    // reconstructs the recorded random answer without rolling another one.
    let selected = choose::select(scope, chooser.register, candidates, 1, false);
    scope.emitter.capture(RECIPIENT_PLAYER);
    scope.emitter.push(Operation::Capture {
        capture_tag: RECIPIENT_PLAYER.tag,
        value: recipient,
    });
    scope.chosen_recipient = Some(selected);
    scope.unread_choice = Some(selected);
    scope.placed_choices += 1;
    Ok(())
}

pub(super) fn consume(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::DealDamage {
        source: ir::ObjectRef::Source,
        amount,
        recipients: ir::Recipients::Chosen,
        preventable: true,
        rider: None,
        additional,
    } = operation
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("chosen recipient of source damage"),
        ));
    };
    let Some(selected) = scope.chosen_recipient.take().filter(|chosen| {
        scope.unread_choice == Some(*chosen)
            && scope.final_step
            && scope.emitter.at_root()
            && additional.is_empty()
            && matches!(
                scope.emitter.effects().last(),
                Some(Operation::Capture { capture_tag, .. }) if *capture_tag == RECIPIENT_PLAYER.tag
            )
    }) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("damage after a recipient choice"),
        ));
    };
    listed_choice::read(scope, selected);
    let amount = lowering.field("amount", |lowering| {
        values::nonnegative(lowering, scope, amount)
    })?;
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.require(Capability::DamageProposal);
    let nonempty = receipt::not_empty(scope, selected);
    scope.emitter.open_block();
    let walker = object_refs::sole(scope, selected);
    let recipient = objects::as_target(scope, walker);
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::Damage,
        inputs: vec![recipient, amount],
    });
    let then_operations = scope.emitter.close_block();
    let player = scope.emitter.register(ValueType::Player);
    scope.emitter.push(Operation::If {
        condition: nonempty,
        then_operations,
        else_operations: vec![
            Operation::LoadCapture {
                out: player,
                capture_tag: RECIPIENT_PLAYER.tag,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![player, amount],
            },
        ],
    });
    Ok(())
}

#[test]
fn recipient_domain_refuses_mismatched_controller_and_nonwalker() {
    use ir::PlayerRef::{Chosen, EventSubject};
    let options = |controller, kind| {
        [ir::Operand::Recipients(ir::Recipients::Union(vec![
            ir::Recipients::Players(ir::PlayerSet::One(Chosen)),
            ir::Recipients::Objects(ir::ObjectSet::Zone {
                kind: ir::ObjectKind::Permanent,
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                filter: ir::ObjectFilter::AllOf(vec![
                    ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(controller)),
                    ir::ObjectFilter::CardType(kind),
                ]),
            }),
        ]))]
    };
    assert!(domain(&options(Chosen, CardType::Planeswalker)).is_some());
    assert!(domain(&options(EventSubject, CardType::Planeswalker)).is_none());
    assert!(domain(&options(Chosen, CardType::Creature)).is_none());
    assert!(domain(&[]).is_none());
}

#[test]
fn controller_recipient_compiles_to_distinct_ordered_steps_without_targets() {
    use vizier_rules::{ActionKind, QueryKind};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (kind, text, random) in [
        (
            "Creature — Goblin",
            "Whenever you cast your first spell each turn, choose an opponent at random. Node Probe deals damage equal to that spell's mana value to that player or a planeswalker that player controls.",
            true,
        ),
        (
            "Enchantment — Aura Curse",
            "Enchant player\nAt the beginning of enchanted player's upkeep, this Aura deals 1 damage to that player or a planeswalker that player controls.",
            false,
        ),
    ] {
        let mut source = super::tests::probe_source(kind, text);
        if random {
            source.power = Some("2".into());
            source.toughness = Some("3".into());
        }
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, super::CompilePath::Node);
        let card = result.unwrap();
        let program = &card
            .abilities
            .iter()
            .find(|a| a.program.captures.contains(&RECIPIENT_PLAYER))
            .expect("one recipient")
            .program;
        let operations = &program.operations;
        let select = operations
            .iter()
            .position(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::ObjectSelection,
                        ..
                    }
                )
            })
            .unwrap();
        assert_eq!(
            operations[..select].iter().any(|op| matches!(
                op,
                Operation::Choose {
                    kind: DecisionKind::PlayerAtRandom,
                    ..
                }
            )),
            random
        );
        assert_eq!(
            operations[select..].iter().any(|op| matches!(
                op,
                Operation::Query {
                    kind: QueryKind::ObjectManaValue,
                    ..
                }
            )),
            random
        );
        assert!(
            !operations
                .iter()
                .any(|op| matches!(op, Operation::ValidateTarget { .. }))
        );
        assert!(vizier_rules::choice_prefix::staged_sequence(program));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
