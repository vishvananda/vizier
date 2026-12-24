//! A controller's sacrifice, private selection and optional difference
//! payment use distinct resolution inputs. Track which outcomes reach
//! each operation so a conditional move cannot drop the final shuffle.
use oracle_ir_grammar::model::ir;
use vizier_rules::{RegionKind, Register, ValueType};

use super::{frame::NodeBody, payment_input, vocabulary};
use crate::ability_spec::{
    ResolutionNumberExpressionSpec as Number, ResolutionObjectChoiceSpec,
    ResolutionPaymentCostSpec, ResolutionPaymentSpec, ResolutionSacrificeSpec,
};
use crate::{
    PermanentType, TargetSpecPredicate, TriggerPlayer::AbilityController, ZoneMoveDestination,
};

/// Outcomes represented by the engine's staged choice procedure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Outcome {
    NoSacrifice,
    NotFound,
    Covered,
    Paid,
    Declined,
}

use Outcome::{Covered, Declined, NoSacrifice, NotFound, Paid};

const OUTCOMES: &[Outcome] = &[NoSacrifice, NotFound, Covered, Paid, Declined];

#[derive(Default)]
struct Choice {
    sacrifice: Option<(u32, PermanentType)>,
    selection: Option<(u32, PermanentType)>,
    payment: Option<(u32, Number)>,
    moved: Vec<Outcome>,
    shuffled: Vec<Outcome>,
}

impl Choice {
    fn complete(&self) -> bool {
        self.shuffled.len() == 4 && self.moved.len() == 3
    }

    fn lower(&mut self, body: &ir::Program, paths: &[Outcome]) -> Option<()> {
        for step in &body.instructions {
            if let ir::Instruction::Effect { operation, result } = step {
                self.effect(operation, result.0, paths)?;
            } else if let ir::Instruction::If {
                condition,
                then,
                otherwise,
            } = step
            {
                let (test, inverse) = super::flow::polarity(condition);
                let enabled = self.test(test, paths)?;
                let (positive, negative): (Vec<_>, Vec<_>) = paths
                    .iter()
                    .copied()
                    .partition(|path| enabled.contains(path) != inverse);
                // Neither arm may hide unsupported operands in dead code.
                if positive.is_empty() || negative.is_empty() {
                    return None;
                }
                self.lower(then, &positive)?;
                self.lower(otherwise, &negative)?;
            } else {
                return None;
            }
        }
        Some(())
    }

    fn effect(&mut self, op: &ir::Operation, result: u32, paths: &[Outcome]) -> Option<()> {
        if let ir::Operation::PayCost {
            player: ir::PlayerRef::AbilityController,
            optional,
            cost,
        } = op
        {
            let [part] = cost.parts.as_slice() else {
                return None;
            };
            if *optional {
                let (paid, _) = self.sacrifice?;
                let (found, _) = self.selection?;
                if paths != [Paid, Declined]
                    || self.payment.is_some()
                    || [paid, found].contains(&result)
                {
                    return None;
                }
                self.payment = Some((result, self.difference(part)?));
            } else {
                if paths != OUTCOMES || self.sacrifice.is_some() {
                    return None;
                }
                self.sacrifice = Some((result, sacrifice_type(part)?));
            }
        } else if let ir::Operation::Search {
            searcher: ir::PlayerRef::AbilityController,
            library_owner: ir::PlayerRef::AbilityController,
            top: None,
            choices,
            also,
            either: false,
            outside: false,
        } = op
        {
            if paths != [NotFound, Covered, Paid, Declined]
                || self.selection.is_some()
                || self.sacrifice?.0 == result
                || !also.is_empty()
            {
                return None;
            }
            let [choice] = choices.as_slice() else {
                return None;
            };
            self.selection = Some((result, search_type(choice)?));
        } else if let ir::Operation::Move {
            objects: ir::ObjectSet::Selected(selected),
            destination,
            qualifiers,
        } = op
        {
            if self.selection?.0 != selected.0 || !qualifiers.is_empty() {
                return None;
            }
            let enters = destination_is_battlefield(destination)?;
            for path in paths {
                if self.moved.contains(path)
                    || self.shuffled.contains(path)
                    || !matches!((path, enters), (Covered | Paid, true) | (Declined, false))
                {
                    return None;
                }
                self.moved.push(*path);
            }
        } else if matches!(
            op,
            ir::Operation::Shuffle {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                excluding: None
            }
        ) {
            self.selection?;
            for path in paths {
                if *path == NoSacrifice
                    || self.shuffled.contains(path)
                    || (*path != NotFound && !self.moved.contains(path))
                {
                    return None;
                }
                self.shuffled.push(*path);
            }
        } else {
            return None;
        }
        Some(())
    }

    fn test(&self, condition: &ir::Condition, paths: &[Outcome]) -> Option<&'static [Outcome]> {
        if let ir::Condition::PaymentChosen(result) = condition {
            if result.0 == self.sacrifice?.0 {
                return Some(&[NotFound, Covered, Paid, Declined]);
            }
            return (result.0 == self.payment.as_ref()?.0 && paths == [Paid, Declined])
                .then_some(&[Paid][..]);
        }
        let ir::Condition::Compare {
            left: ir::Expr::CountObjects(objects),
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::Greater,
                    value: ir::Expr::Constant(0),
                },
        } = condition
        else {
            return None;
        };
        let (selection, _) = self.selection?;
        if paths.contains(&NoSacrifice)
            || paths
                .iter()
                .any(|path| self.shuffled.contains(path) || self.moved.contains(path))
        {
            return None;
        }
        if matches!(objects.as_ref(),ir::ObjectSet::Selected(id) if id.0 == selection) {
            return Some(&[Covered, Paid, Declined]);
        }
        let ir::ObjectSet::Matching {
            objects: pool,
            filter:
                ir::ObjectFilter::Property {
                    property: ir::Property::ManaValue,
                    test:
                        ir::NumberTest::Compare {
                            comparison: ir::Comparison::LessOrEqual,
                            value,
                        },
                },
        } = objects.as_ref()
        else {
            return None;
        };
        if !matches!(pool.as_ref(),ir::ObjectSet::Selected(id) if id.0 == selection) {
            return None;
        }
        self.paid_value(value)?;
        Some(&[Covered])
    }

    /// Resolution object 0 is the input immediately before the committed sacrifice.
    fn paid_value(&self, expr: &ir::Expr) -> Option<Number> {
        let ir::Expr::ObjectProperty {
            object,
            property: ir::Property::ManaValue,
            information: ir::Information::CurrentOrLastKnown,
        } = expr
        else {
            return None;
        };
        let input = payment_input::cost_object_input(object)?;
        let (receipt, _) = self.sacrifice?;
        (matches!(input.payment,ir::PaymentRef::Resolution(id) if id.0 == receipt)
            && input.component == [0]
            && matches!(input.view, ir::CostObjectView::Inputs)
            && matches!(input.phase, ir::ObjectPhase::Before))
        .then_some(Number::ObjectManaValue { object_index: 0 })
    }

    fn difference(&self, part: &ir::CostPart) -> Option<Number> {
        let ir::CostPart::ManaWithX {
            mana,
            x: Some(ir::Expr::Subtract(left, right)),
        } = part
        else {
            return None;
        };
        let (selection, _) = self.selection?;
        if !matches!(mana.as_slice(), [ir::ManaSymbol::X])
            || !matches!(left.as_ref(),ir::Expr::Earlier {
                what:ir::EarlierObjects::Found,measure:ir::ObjectMeasure::Of(ir::Property::ManaValue),
                result,filter:None,by:None,
            } if result.as_ref().is_none_or(|id|id.0==selection))
        {
            return None;
        }
        Some(Number::SubtractFloorZero {
            minuend: Box::new(Number::ObjectManaValue { object_index: 1 }),
            subtrahend: Box::new(self.paid_value(right)?),
        })
    }
}

fn sacrifice_type(part: &ir::CostPart) -> Option<PermanentType> {
    let ir::CostPart::Sacrifice {
        choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
        objects:
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: ir::ObjectFilter::CardType(kind),
            },
    } = part
    else {
        return None;
    };
    vocabulary::permanent_type(kind)
}

fn search_type(choice: &ir::SearchChoice) -> Option<PermanentType> {
    let ir::SearchChoice {
        count: ir::Count::UpTo(ir::Expr::Constant(1)),
        filter: ir::ObjectFilter::CardType(kind),
        constraints,
    } = choice
    else {
        return None;
    };
    if !constraints.is_empty() {
        return None;
    }
    vocabulary::permanent_type(kind)
}

fn destination_is_battlefield(destination: &ir::MovementDestination) -> Option<bool> {
    if let ir::MovementDestination::Battlefield {
        controller: ir::EntryController::Player(ir::PlayerRef::AbilityController),
        arrival:
            ir::BattlefieldArrival {
                controller: None,
                tapped: false,
                counters,
                states,
            },
    } = destination
    {
        return (counters.is_empty() && states.is_empty()).then_some(true);
    }
    if let ir::MovementDestination::OwnersGraveyard(ir::CardArrival { counters, states }) =
        destination
    {
        return (counters.is_empty() && states.is_empty()).then_some(false);
    }
    None
}

fn move_and_shuffle(destination: ZoneMoveDestination) -> Option<vizier_rules::Program> {
    let shuffle = crate::compiler_library_search::shuffle::operation(
        Register::new(0, ValueType::Player),
        None,
        1,
    );
    crate::compiler_ordered_zones::selected_region_program(
        RegionKind::Library,
        destination,
        Some(shuffle),
    )
}

pub(super) fn lower(program: &ir::Program) -> Option<NodeBody> {
    let mut binding = Choice::default();
    binding.lower(program, OUTCOMES)?;
    if !binding.complete() {
        return None;
    }
    let (_, sacrificed) = binding.sacrifice?;
    let (_, found) = binding.selection?;
    let (_, cost) = binding.payment?;
    // The runtime checks the comparison using these same two object
    // indices, and skips the prompt when the difference is zero.
    Some(NodeBody {
        controller_sacrifice: Some(Box::new(ResolutionSacrificeSpec {
            unless_opponent_counters: None,
            predicate: TargetSpecPredicate::PermanentTypes(vec![sacrificed]),
            controller: AbilityController,
            chooser: crate::ResolutionSacrificeChooser::Controller,
            exclude_source: false,
            source_only: false,
            minimum: 1,
            effect_on: crate::ResolutionSacrificeOutcome::Sacrificed,
        })),
        object_choice: Some(Box::new(ResolutionObjectChoiceSpec {
            predicate: TargetSpecPredicate::ZoneCards {
                zone: crate::AbilityZone::Library,
                card_types: vec![found],
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
            },
            source_player: AbilityController,
            chooser: AbilityController,
            minimum: 0,
            maximum: 1,
            reveal: false,
        })),
        payment: Some(Box::new(ResolutionPaymentSpec {
            cost: ResolutionPaymentCostSpec::DynamicGeneric(cost),
            payer: AbilityController,
            effect_on: crate::ResolutionPaymentOutcome::Paid,
            repetition: crate::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        })),
        payment_alternate: Some(move_and_shuffle(ZoneMoveDestination::OwnerRegion {
            region: RegionKind::Graveyard,
            placement: crate::ZoneMovePlacement::Top,
        })?),
        ..NodeBody::from_program(move_and_shuffle(
            ZoneMoveDestination::SourceControllerBattlefield,
        )?)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered() -> Choice {
        Choice {
            sacrifice: Some((11, PermanentType::Artifact)),
            selection: Some((23, PermanentType::Artifact)),
            ..Choice::default()
        }
    }

    #[test]
    fn staged_sacrifice_search_keeps_the_two_prices_and_their_producers_separate() {
        let difference: serde_json::Value = serde_json::from_str(r#"{"ManaWithX":{
            "mana":["X"],"x":{"kind":"Subtract","args":[
                {"kind":"Earlier","args":{"what":"Found","measure":{"Of":"ManaValue"},"result":23,"filter":null,"by":null}},
                {"kind":"ObjectProperty","args":{"property":"ManaValue","information":"CurrentOrLastKnown",
                  "object":{"kind":"Query","args":{"index":0,"objects":{"kind":"CostObjects","args":{
                  "component":[0],"phase":"Before","payment":{"Resolution":11},"view":"Inputs"}}}}}}
            ]}}}"#).unwrap();
        let choice = offered();
        let price = |input| choice.difference(&serde_json::from_value(input).unwrap());
        assert!(matches!(
            price(difference.clone()),
            Some(Number::SubtractFloorZero { .. })
        ));
        for (path, value) in [
            ("/ManaWithX/x/args/0/args/result", serde_json::json!(11)),
            (
                "/ManaWithX/x/args/1/args/object/args/index",
                serde_json::json!(1),
            ),
            (
                "/ManaWithX/x/args/1/args/object/args/objects/args/payment/Resolution",
                serde_json::json!(23),
            ),
            (
                "/ManaWithX/x/args/1/args/object/args/objects/args/component/0",
                serde_json::json!(1),
            ),
            (
                "/ManaWithX/x/args/1/args/object/args/objects/args/phase",
                serde_json::json!("After"),
            ),
        ] {
            let mut changed = difference.clone();
            *changed.pointer_mut(path).unwrap() = value;
            assert!(price(changed).is_none(), "{path}");
        }
    }

    #[test]
    fn staged_sacrifice_search_requires_one_shuffle_even_without_a_selection() {
        let mut choice = offered();
        choice.payment = Some((34, Number::ObjectManaValue { object_index: 1 }));
        let shuffle = ir::Operation::Shuffle {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            excluding: None,
        };
        assert!(choice.effect(&shuffle, 42, &[Paid]).is_none());
        assert!(choice.effect(&shuffle, 42, &[NoSacrifice]).is_none());
        choice.moved.extend([Covered, Paid, Declined]);
        choice
            .effect(&shuffle, 42, &[Covered, Paid, Declined])
            .unwrap();
        assert!(!choice.complete());
        choice.effect(&shuffle, 43, &[NotFound]).unwrap();
        assert!(choice.complete());
        assert!(choice.effect(&shuffle, 44, &[NotFound]).is_none());
    }
}
