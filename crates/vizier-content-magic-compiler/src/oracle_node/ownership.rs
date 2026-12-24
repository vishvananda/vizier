//! Resolve ownership changes against a revealed object and a physical card.
//! Owner, controller, and payer can be three different players (400.3, 407.3).

use super::{Payment, Resolution, Scope};
use crate::RandomHandProcedureKind;
use ir::{
    MovementDestination as Destination, ObjectRef as Object, ObjectSet as Set, Operation, PlayerRef,
};
use oracle_ir_grammar::model::ir;

fn payer_target(player: &PlayerRef) -> bool {
    matches!(
        player,
        PlayerRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Card {
    Source,
    Revealed(u32),
}

fn card(object: &Object) -> Option<Card> {
    if let Object::Query { objects, index: 0 } = object
        && let Set::Observed(result) = objects.as_ref()
    {
        return Some(Card::Revealed(result.0));
    }
    matches!(object,Object::CurrentCard(source) if matches!(source.as_ref(),Object::Source))
        .then_some(Card::Source)
}

fn operand(value: &ir::Operand) -> Option<Card> {
    let ir::Operand::Object(object) = value else {
        return None;
    };
    card(object)
}

#[derive(Clone, Copy)]
enum Fact {
    Observed(u32),
    Exchange(Card, Card),
    Hand(Card),
    Graveyard(Card),
}

fn fact(operation: &Operation, result: u32) -> Option<Fact> {
    if let Operation::RevealFromHand {
        actor: ir::PlayerSet::One(actor),
        cards: ir::ObjectFilter::Any,
        count: Some(ir::Expr::Constant(1)),
        at_random: true,
    } = operation
    {
        return (payer_target(actor) && result != u32::MAX).then_some(Fact::Observed(result));
    }
    if let Operation::Exchange {
        kind: ir::ExchangeKind::Ownership,
        first,
        second,
        until: None,
    } = operation
    {
        return Some(Fact::Exchange(operand(first)?, operand(second)?));
    }
    let Operation::Move {
        objects: Set::One(object),
        destination,
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !qualifiers.is_empty() {
        return None;
    }
    let object = card(object)?;
    if let Destination::Hand {
        player: PlayerRef::AbilityController,
        arrival,
    } = destination
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
    {
        return Some(Fact::Hand(object));
    }
    if let Destination::OwnersGraveyard(arrival) = destination
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
    {
        return Some(Fact::Graveyard(object));
    }
    None
}

/// The exchange changes both owners before either move. Rule 400.3
/// redirects the revealed card to its new owner's hand, including when
/// another player controlled the sacrificed permanent.
#[derive(Default)]
struct Exchange {
    observed: Option<Card>,
    swapped: bool,
    hand: bool,
    graveyard: bool,
}

impl Exchange {
    fn bind(&mut self, fact: Fact, receipt: u32) -> bool {
        match fact {
            Fact::Observed(id) if self.observed.is_none() && id != receipt => {
                self.observed = Some(Card::Revealed(id));
            }
            Fact::Exchange(first, second)
                if !self.swapped && self.observed == Some(first) && second == Card::Source =>
            {
                self.swapped = true;
            }
            Fact::Hand(object) if self.swapped && !self.hand && self.observed == Some(object) => {
                self.hand = true;
            }
            Fact::Graveyard(Card::Source) if self.hand && !self.graveyard => self.graveyard = true,
            Fact::Observed(_) | Fact::Exchange(_, _) | Fact::Hand(_) | Fact::Graveyard(_) => {
                return false;
            }
        }
        true
    }

    fn program(receipt: u32, body: &ir::Program) -> Option<vizier_rules::Program> {
        let mut exchange = Self::default();
        for instruction in &body.instructions {
            let ir::Instruction::Effect { result, operation } = instruction else {
                return None;
            };
            if !exchange.bind(fact(operation, result.0)?, receipt) {
                return None;
            }
        }
        exchange.graveyard.then(alternate)
    }
}

fn alternate() -> vizier_rules::Program {
    crate::compiler_discard::lower_random_hand_procedure(
        crate::AbilityKind::Activated,
        RandomHandProcedureKind::RevealRandomCardAndExchangeOwnership,
    )
}

pub(in crate::oracle_node) fn valid_activation(
    cost: &crate::oracle_node::activation::NodeActivation,
    program: Option<&vizier_rules::Program>,
) -> bool {
    if !program.is_some_and(|p| p == &alternate()) {
        return true;
    }
    let mut expected = crate::oracle_node::activation::empty();
    expected.taps_source = true;
    expected.source_disposition = crate::ActivationSourceDisposition::Sacrifice;
    cost == &expected
}

pub(in crate::oracle_node) fn supports(scope: &Scope, targets: &[crate::TargetSpec]) -> bool {
    scope.resolution == Resolution::Activated
        && targets
            == [crate::ability_spec::one(
                crate::TargetSpecPredicate::OpponentPlayer,
            )]
        && scope.controller_sacrifice.is_none()
        && scope.continuous.is_empty()
        && scope
            .payment_alternate
            .as_ref()
            .is_some_and(|p| p == &alternate())
        && scope.payment.as_ref().is_some_and(|payment| {
            payment.payer == (crate::TriggerPlayer::TargetPlayer { target_group: 1 })
                && matches!(
                    payment.cost,
                    crate::ResolutionPaymentCostSpec::Life { amount: 1.. }
                )
                && payment.effect_on == crate::ResolutionPaymentOutcome::Paid
                && payment.repetition == crate::ResolutionPaymentRepetition::Once
                && payment.preparation_effects.is_empty()
                && payment.alternate_effects.is_empty()
        })
}

pub(super) fn lower(scope: &mut Scope, pair: &Payment<'_>) -> bool {
    if scope.resolution != Resolution::Activated
        || !pair.optional
        || !payer_target(pair.player)
        || scope.payment.is_some()
        || scope.payment_alternate.is_some()
    {
        return false;
    }
    let [ir::CostPart::Life(ir::Expr::Constant(amount))] = pair.cost.parts.as_slice() else {
        return false;
    };
    let Ok(amount @ 1..) = u16::try_from(*amount) else {
        return false;
    };
    let (accepted, declined) = if pair.negated {
        (pair.otherwise, pair.then)
    } else {
        (pair.then, pair.otherwise)
    };
    let Some(bound) = scope.bindings.single_target() else {
        return false;
    };
    if !accepted.instructions.is_empty()
        || !scope.bindings.opponent_targets.contains(&bound.register)
        || !scope.emitter.validated_target_prefix(bound.register)
    {
        return false;
    }
    let Some(program) = Exchange::program(pair.receipt, declined) else {
        return false;
    };
    scope.payment_alternate = Some(program);
    scope.payment = Some(crate::ResolutionPaymentSpec {
        payer: crate::TriggerPlayer::TargetPlayer { target_group: 1 },
        cost: crate::ResolutionPaymentCostSpec::Life { amount },
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    true
}

/// The same single-card observation can instead feed conditional
/// discard payments. Each branch must classify that observation and
/// calculate its own life amount from it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PaymentDomain {
    Land,
    Nonland,
}

fn payment_domain(condition: &ir::Condition, revealed: u32) -> Option<PaymentDomain> {
    use ir::ObjectFilter as Filter;
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(counted),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    let Set::Matching { objects, filter } = counted.as_ref() else {
        return None;
    };
    if !matches!(objects.as_ref(),Set::Observed(result) if result.0==revealed) {
        return None;
    }
    if matches!(filter, Filter::CardType(CardType::Land)) {
        Some(PaymentDomain::Land)
    } else if matches!(filter,Filter::Not(excluded) if matches!(excluded.as_ref(),Filter::CardType(CardType::Land)))
    {
        Some(PaymentDomain::Nonland)
    } else {
        None
    }
}

impl PaymentDomain {
    fn accepts(self, cost: &ir::Cost, revealed: u32) -> bool {
        let [ir::CostPart::Life(amount)] = cost.parts.as_slice() else {
            return false;
        };
        match self {
            Self::Land => matches!(amount, ir::Expr::Constant(1)),
            Self::Nonland => {
                matches!(amount,ir::Expr::ObjectProperty{object,property:ir::Property::ManaValue,information:ir::Information::CurrentOrLastKnown}
                if card(object)==Some(Card::Revealed(revealed)))
            }
        }
    }

    fn offer(self, body: &ir::Program, revealed: u32) -> Option<u32> {
        let mut offer = None;
        let mut settled = None;
        for instruction in &body.instructions {
            if settled.is_some() {
                return None;
            }
            if let ir::Instruction::Effect {
                result,
                operation:
                    Operation::PayCost {
                        player,
                        optional: true,
                        cost,
                    },
            } = instruction
            {
                if offer.is_some()
                    || result.0 == revealed
                    || result.0 == u32::MAX
                    || !payer_target(player)
                    || !self.accepts(cost, revealed)
                {
                    return None;
                }
                offer = Some(result);
            } else if let ir::Instruction::If {
                condition,
                then,
                otherwise,
            } = instruction
            {
                let receipt = offer.take()?;
                let (accepted, declined) = if super::tests_payment(condition, receipt)? {
                    (otherwise, then)
                } else {
                    (then, otherwise)
                };
                if !accepted.instructions.is_empty()
                    || !matches!(
                        declined.instructions.as_slice(),
                        [ir::Instruction::Effect {
                            operation: Operation::DiscardObjects {
                                objects: Set::Earlier {
                                    what: ir::EarlierObjects::Revealed,
                                    by: None
                                }
                            },
                            ..
                        }]
                    )
                {
                    return None;
                }
                settled = Some(receipt.0);
            } else {
                return None;
            }
        }
        settled
    }
}

fn life_offers(body: &ir::Program) -> Option<()> {
    let mut revealed = None;
    let mut land = None;
    let mut nonland = None;
    for instruction in &body.instructions {
        if let ir::Instruction::Effect { operation, result } = instruction {
            let Fact::Observed(id) = fact(operation, result.0)? else {
                return None;
            };
            if revealed.replace(id).is_some() {
                return None;
            }
        } else if let ir::Instruction::If {
            condition,
            then,
            otherwise,
        } = instruction
            && otherwise.instructions.is_empty()
        {
            let id = revealed?;
            let domain = payment_domain(condition, id)?;
            let slot = match domain {
                PaymentDomain::Land => &mut land,
                PaymentDomain::Nonland => &mut nonland,
            };
            if slot.replace(domain.offer(then, id)?).is_some() {
                return None;
            }
        } else {
            return None;
        }
    }
    (land? != nonland?).then_some(())
}

pub(in crate::oracle_node) fn conditional_life(scope: &mut Scope, body: &ir::Program) -> bool {
    if scope.resolution != Resolution::Activated
        || scope.extent != super::Extent::Whole
        || !scope.bindings.single_player_target()
    {
        return false;
    }
    let Some(player) = scope.bindings.single_target() else {
        return false;
    };
    if !scope.emitter.validated_target_prefix(player.register) || life_offers(body).is_none() {
        return false;
    }
    let program = crate::compiler_discard::lower_random_hand_procedure(
        crate::AbilityKind::Activated,
        RandomHandProcedureKind::RevealRandomCardForConditionalLife,
    );
    let mut emitter = crate::oracle_node::emit::Emitter::default();
    if !emitter.install_unbound_sole_program(program) {
        return false;
    }
    scope.emitter = emitter;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exchange_ownership_receipt_requires_both_original_cards() {
        let mut exchange = Exchange::default();
        assert!(!exchange.bind(Fact::Observed(3), 3));
        assert!(exchange.bind(Fact::Observed(6), 3));
        assert!(!exchange.bind(Fact::Hand(Card::Revealed(6)), 3));
        assert!(!exchange.bind(Fact::Exchange(Card::Revealed(7), Card::Source), 3));
        assert!(exchange.bind(Fact::Exchange(Card::Revealed(6), Card::Source), 3));
        assert!(!exchange.bind(Fact::Hand(Card::Source), 3));
        assert!(exchange.bind(Fact::Hand(Card::Revealed(6)), 3));
        assert!(!exchange.bind(Fact::Graveyard(Card::Revealed(6)), 3));
        assert!(exchange.bind(Fact::Graveyard(Card::Source), 3));
    }
    #[test]
    fn revealed_card_life_cost_reads_only_the_original_observation() {
        let cost = |id: u32| {
            serde_json::from_value::<ir::Cost>(serde_json::json!({"parts":[{"Life":{"kind":"ObjectProperty","args":{
            "object":{"kind":"Query","args":{"objects":{"kind":"Observed","args":id},"index":0}},
            "property":"ManaValue","information":"CurrentOrLastKnown"
        }}}]})).unwrap()
        };
        assert!(PaymentDomain::Nonland.accepts(&cost(4), 4));
        assert!(!PaymentDomain::Nonland.accepts(&cost(5), 4));
        assert!(!PaymentDomain::Land.accepts(&cost(4), 4));
        let source:crate::CardSource=serde_json::from_str(r#"{"oracle_id":"3ec1ccd7-4970-4032-be7a-9e76ca6a139e","name":"Wand of Ith","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{3}, {T}: Target player reveals a card at random from their hand. If it's a land card, that player discards it unless they pay 1 life. If it isn't a land card, the player discards it unless they pay life equal to its mana value. Activate only during your turn."}"#).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let oracle = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = oracle.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            crate::oracle_node::CompilePath::Node,
            "{:?}",
            oracle.audit_nodes(&source)
        );
        let card = result.unwrap();
        let activation = &card.abilities[0];
        assert_eq!(
            activation.spec.activation.as_ref().unwrap().timing,
            crate::ActivationTiming::ControllerTurn
        );
        assert_eq!(
            activation.program,
            crate::compiler_discard::lower_random_hand_procedure(
                crate::AbilityKind::Activated,
                RandomHandProcedureKind::RevealRandomCardForConditionalLife
            )
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
