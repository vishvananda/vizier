//! Bind a private look to a cast offer or a conditional reveal. The offer
//! asks its own question and never pays the cost of a public reveal.

use super::{Extent, Lowered, Lowering, NodeCapability, Payment, Resolution, Scope, body, objects};
use oracle_ir_grammar::model::ir;
use vizier_content_magic::inspection::{self, Test};
use vizier_rules::{
    ActionKind, Capability, Operation, Program, Register, ValueType, choice_prefix,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::oracle_node) enum Stage {
    Looked,
    Offered,
    Matched(Test),
    Revealed,
    RevealedCardType(vizier_content_magic::RegionCardType),
}

fn paid_action(cost: &ir::Cost) -> Option<&ir::Operation> {
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [ir::Instruction::Effect { operation, .. }] = body.instructions.as_slice() else {
        return None;
    };
    Some(operation)
}

pub(super) fn pay(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
) -> Option<Lowered<()>> {
    if scope.resolution != Resolution::Triggered
        || !matches!(
            scope.event_player,
            super::super::bindings::EventPlayer::Unavailable
                | super::super::bindings::EventPlayer::Requested
        )
        || scope.optional_resolution
        || scope.payment.is_some()
        || scope.bindings.announces()
        || !scope.bindings.has_source()
        || !pair.optional
        || pair.negated
        || !pair.otherwise.instructions.is_empty()
        || !matches!(pair.player, ir::PlayerRef::AbilityController)
    {
        return None;
    }
    let (cards, next) = match (scope.inspection, paid_action(pair.cost)?) {
        (
            None,
            ir::Operation::LookAt {
                player: ir::PlayerRef::AbilityController,
                objects,
            },
        ) => (objects, Stage::Looked),
        (Some(Stage::Matched(test)), ir::Operation::Reveal { objects }) => {
            let revealed = match test {
                Test::SharesSourceCreatureType => Stage::Revealed,
                Test::CardType(kind) => Stage::RevealedCardType(kind),
            };
            (objects, revealed)
        }
        _ => return None,
    };
    if !matches!(
        objects::prefix(cards),
        Ok((ir::PlayerRef::AbilityController, 1))
    ) {
        return None;
    }
    scope.inspection = Some(next);
    Some(continue_paid(lowering, scope, pair.then))
}

fn continue_paid(lowering: &mut Lowering, scope: &mut Scope, program: &ir::Program) -> Lowered<()> {
    let previous = std::mem::replace(&mut scope.extent, Extent::Whole);
    let result = lowering.field("then", |lowering| {
        body::lower_program(lowering, scope, program)
    });
    scope.extent = previous;
    result?;
    if !matches!(
        scope.inspection,
        Some(Stage::Offered | Stage::Revealed | Stage::RevealedCardType(_))
    ) {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("a reveal or offer of the inspected card after a payment"),
        ));
    }
    Ok(())
}

pub(super) fn guard(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
    sole: bool,
) -> Lowered<()> {
    if sole
        && otherwise.instructions.is_empty()
        && let ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Query { objects, index: 0 },
            filter,
        } = condition
        && matches!(
            objects.as_ref(),
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    zone: ir::EventZone::Library,
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController)
                },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::Any
            }
        )
    {
        let test = if let ir::ObjectFilter::CardType(kind) = filter {
            super::super::vocabulary::card_type(kind).map(Test::CardType)
        } else {
            matches!(
                filter,
                ir::ObjectFilter::Shares {
                    property: ir::DistinctProperty::CreatureTypes,
                    with: ir::ObjectRef::Source,
                }
            )
            .then_some(Test::SharesSourceCreatureType)
        };
        if let Some(test) = test {
            scope.inspection = Some(Stage::Matched(test));
            return continue_paid(lowering, scope, then);
        }
    }
    Err(lowering.refuse(
        "Condition",
        condition,
        NodeCapability::Engine("test of the top card that was looked at"),
    ))
}

/// Prepend only the inspection decisions. The ordinary resolution owns
/// the payoff, including any decision to cast the inspected card.
pub(in crate::oracle_node) fn finish(
    lowering: &mut Lowering,
    program: &ir::Program,
    scope: &Scope,
    resolution: &mut Program,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("private look and continuation"),
        )
    };
    if scope.optional_resolution || scope.payment.is_some() || scope.scheduled.is_some() {
        return Err(invalid(lowering));
    }
    let test = match scope.inspection {
        Some(Stage::Offered) => None,
        Some(Stage::Revealed) => Some(Test::SharesSourceCreatureType),
        Some(Stage::RevealedCardType(kind)) => Some(Test::CardType(kind)),
        None | Some(Stage::Looked | Stage::Matched(_)) => return Err(invalid(lowering)),
    };
    let prefix = test.map_or_else(inspection::look_prefix, inspection::prefix);
    let size = prefix.len();
    let composed = with_prefix(resolution.clone(), prefix).ok_or_else(|| invalid(lowering))?;
    // The replayed forms keep no capture. The cursor captures again what a
    // payoff such as a pump takes after the last wait.
    *resolution = if test == Some(Test::SharesSourceCreatureType)
        && resolution.captures.is_empty()
        && replayed(&composed, resolution)
    {
        composed
    } else {
        staged(composed, size).ok_or_else(|| invalid(lowering))?
    };
    Ok(())
}

/// Whether the engine rebuilds every wait of the flat program by replaying it.
/// The opponents' discard has a rebuild of its own, and a payoff of the fixed
/// family that asks nothing has no third wait.
fn replayed(composed: &Program, payoff: &Program) -> bool {
    vizier_content_magic::kinship::is_discard(composed)
        || payoff.captures.is_empty()
            && !payoff
                .required_capabilities
                .contains(&Capability::PlayerDecision)
            && vizier_content_magic::decode_kinship_payoff(composed).is_ok()
}

/// Whether the program validates the input as its live source. The engine
/// gives the source to such an input when the ability announces no target.
fn is_live_source(program: &Program, input: Register) -> bool {
    input.value_type == ValueType::Target
        && program.operations.iter().any(|operation| {
            matches!(operation, Operation::ValidateTarget { target, target_spec }
                if *target == input
                    && *target_spec == vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC)
        })
}

/// The form for any other payoff. A flat program ends early at a declined
/// choice, and the instruction cursor cannot pass such an end. So each rest of
/// the program goes inside the branch that reaches it, and every wait is then
/// one that the cursor rebuilds (rule 608.2c).
fn staged(mut composed: Program, prefix: usize) -> Option<Program> {
    // A rebuild validates an input before the first wait. A source that left
    // only makes its own instructions do nothing (rule 400.7).
    let (mut operations, mut block): (Vec<_>, Vec<_>) = composed
        .operations
        .split_off(prefix)
        .into_iter()
        .partition(|operation| matches!(operation, Operation::ValidateTarget { .. }));
    if matches!(block.last(), Some(Operation::Return)) {
        block.pop();
    }
    // The prefix has a fixed length, so this is linear in the payoff.
    for operation in std::mem::take(&mut composed.operations).into_iter().rev() {
        if let Operation::If { condition, .. } = operation {
            block = vec![Operation::If {
                condition,
                then_operations: block,
                else_operations: vec![],
            }];
        } else {
            block.insert(0, operation);
        }
    }
    operations.append(&mut block);
    operations.push(Operation::Return);
    composed.operations = operations;
    (choice_prefix::staged_sequence(&composed)
        && !composed
            .operations
            .iter()
            .any(choice_prefix::bypasses_cursor))
    .then_some(composed)
}

pub(crate) fn compose(payoff: Program) -> Option<Program> {
    with_prefix(payoff, vizier_content_magic::kinship::prefix())
}

fn with_prefix(mut payoff: Program, mut operations: Vec<Operation>) -> Option<Program> {
    let source = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let map = |register: Register| {
        if payoff.parameters.contains(&register) {
            if register.value_type == ValueType::Object {
                return source;
            }
            if register.value_type == ValueType::Player {
                return player;
            }
            if register.value_type == ValueType::Ability {
                return Register::new(10, ValueType::Ability);
            }
        }
        Register::new(register.index + 16, register.value_type)
    };
    if payoff.parameters.iter().any(|r| {
        !matches!(
            r.value_type,
            ValueType::Object | ValueType::Player | ValueType::Ability | ValueType::Definition
        ) && !is_live_source(&payoff, *r)
    }) {
        return None;
    }
    // The source as a recipient and the definitions of created tokens stay
    // inputs of their own, in their order.
    let recipients = payoff
        .parameters
        .iter()
        .filter(|r| matches!(r.value_type, ValueType::Target | ValueType::Definition))
        .map(|r| map(*r))
        .collect::<Vec<_>>();
    let mut body = payoff.operations.clone();
    // Only the reveal prefix tests the inspected card and asks for a
    // second Boolean. A cast offer owns its own choice in the payoff.
    let reveal = matches!(
        operations.last(),
        Some(Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Reveal,
            ..
        })
    );
    crate::compiler_program_remap::operations(&mut body, &map, if reveal { 2 } else { 1 });
    operations.extend(body);
    let has_ability = payoff
        .parameters
        .iter()
        .any(|r| r.value_type == ValueType::Ability);
    payoff.parameters = vec![source, player];
    if has_ability {
        payoff
            .parameters
            .push(Register::new(10, ValueType::Ability));
    }
    payoff.parameters.extend(recipients);
    payoff.kind = vizier_rules::ProgramKind::TriggerResolution;
    payoff.operations = operations;
    payoff.required_capabilities.extend([
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::RegionQuery,
        Capability::CoreAction(ActionKind::InspectLibraryTop),
    ]);
    if reveal {
        payoff
            .required_capabilities
            .extend([Capability::StateQuery, Capability::RevealProposal]);
    }
    Some(payoff)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_content_magic::{PermanentType, RegionCardType};
    use vizier_rules::{ObjectPredicate, ProgramKind, ProposalKind, QueryKind, SelectorKind};

    #[test]
    fn optional_look_guards_one_private_spell_offer() {
        let source = crate::oracle_node::tests::probe_source(
            "Enchantment",
            "At the beginning of your upkeep, you may look at the top card of your library. \
             You may cast it without paying its mana cost if it's an instant or sorcery spell.",
        );
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, crate::oracle_node::CompilePath::Node);
        let card = card.unwrap();
        let program = &card.abilities[0].program;
        assert!(choice_prefix::staged_sequence(program));
        assert!(
            !program
                .required_capabilities
                .contains(&Capability::RevealProposal)
        );
        let [
            Operation::Select { .. },
            Operation::Choose {
                out: answer,
                continuation_slot: 0,
                ..
            },
            Operation::If {
                condition,
                then_operations,
                else_operations,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            panic!("expected one optional inspection")
        };
        assert_eq!(answer, condition);
        assert!(else_operations.is_empty());
        let [
            Operation::ConstInt { value: 1, .. },
            Operation::ApplyAction {
                kind: ActionKind::InspectLibraryTop,
                ..
            },
            ..,
            Operation::ApplyAction {
                kind: ActionKind::OfferPlays,
                inputs,
                continuation_slot: Some(1),
                ..
            },
        ] = then_operations.as_slice()
        else {
            panic!("expected the offer inside the look branch")
        };
        let [player, cards, terms, plays, face] = inputs.as_slice() else {
            panic!("expected one spell offer without a mana value bound")
        };
        assert_eq!(*player, Register::new(1, ValueType::Player));
        assert!(then_operations.iter().any(|op| matches!(
            op,
            Operation::Select {
                selector: SelectorKind::TopObjectsInRegion,
                maximum: 1,
                out,
                ..
            } if out == cards
        )));
        let constant = |register: &Register| {
            then_operations
                .iter()
                .find_map(|operation| {
                    if let Operation::ConstInt { out, value } = operation
                        && out == register
                    {
                        return Some(*value);
                    }
                    None
                })
                .unwrap()
        };
        let terms = vizier_rules::OfferTerms::from_code(constant(terms)).unwrap();
        assert!(terms.terms.free && !terms.mandatory && !terms.lands);
        assert_eq!(constant(plays), 1);
        let face =
            vizier_rules::OfferFace::from_code(u32::try_from(constant(face)).unwrap()).unwrap();
        assert_eq!(
            face.card_types,
            RegionCardType::Instant.runtime_bit() | RegionCardType::Sorcery.runtime_bit()
        );
    }

    #[test]
    fn inspected_card_type_gates_a_second_resumable_election() {
        for kind in [
            RegionCardType::Permanent(PermanentType::Creature),
            RegionCardType::Instant,
        ] {
            let prefix = inspection::prefix(Test::CardType(kind));
            let [
                _,
                Operation::Choose {
                    continuation_slot: 0,
                    ..
                },
                Operation::If { .. },
                _,
                Operation::ApplyAction {
                    kind: ActionKind::InspectLibraryTop,
                    ..
                },
                Operation::ResolveRegion { .. },
                Operation::Select {
                    out: top,
                    selector: SelectorKind::TopObjectsInRegion,
                    maximum: 1,
                    ..
                },
                Operation::SelectMatching {
                    out: matching,
                    objects,
                    predicate: ObjectPredicate::CardTypes(mask),
                    maximum: 1,
                    ..
                },
                Operation::Query {
                    kind: QueryKind::ObjectSetSize,
                    inputs,
                    out: count,
                },
                Operation::CompareInt {
                    left, out: passed, ..
                },
                Operation::If { condition, .. },
                _,
                Operation::Choose {
                    continuation_slot: 1,
                    out: answer,
                    ..
                },
                Operation::If {
                    condition: elected, ..
                },
                Operation::Select {
                    selector: SelectorKind::PlayersInTurnOrder,
                    out: viewers,
                    ..
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::Reveal,
                    inputs: reveal,
                },
            ] = prefix.as_slice()
            else {
                panic!("expected two guarded choices and one reveal")
            };
            assert_eq!(*mask, kind.runtime_bit());
            assert_eq!(objects, top);
            assert_eq!(inputs.as_slice(), &[*matching]);
            assert_eq!(left, count);
            assert_eq!(condition, passed);
            assert_eq!(elected, answer);
            assert_eq!(reveal.as_slice(), &[*top, *viewers]);
            let length = prefix.len();
            let mut scope = Scope::default();
            scope.emitter.begin_body();
            let payoff = scope.emitter.finish(ProgramKind::TriggerResolution);
            let composed = with_prefix(payoff, prefix).unwrap();
            assert!(staged(composed, length).is_some());
        }
    }
}
