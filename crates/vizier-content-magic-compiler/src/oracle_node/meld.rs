//! Link the partner predicate, choice, face-up exile and meld receipt
//! (rule 701.38). Component identities are checked on the normalized face.
use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::ProgramKind;

#[derive(Debug)]
pub(super) enum Stage {
    Attackers(u32),
    OpponentsLost(u32),
    ControllerGained,
    Eligible(Partner),
    Selected(Partner, u32),
    Exiled(Partner, u32),
    Complete {
        partner: String,
        result: String,
        attacking: bool,
    },
}

#[derive(Debug)]
pub(super) struct Partner {
    name: String,
    attacking: bool,
}

impl Stage {
    pub(super) fn accepts(&self, instruction: &ir::Instruction) -> bool {
        use ir::Instruction::{Effect, If};
        use ir::Operation::{ChooseObjects, GainLife, LoseLife, Meld, Move};
        match self {
            Self::Attackers(_) => matches!(
                instruction,
                Effect {
                    operation: LoseLife { .. },
                    ..
                }
            ),
            Self::OpponentsLost(_) => matches!(
                instruction,
                Effect {
                    operation: GainLife { .. },
                    ..
                }
            ),
            Self::ControllerGained => matches!(instruction, If { .. }),
            Self::Eligible(_) => matches!(
                instruction,
                Effect {
                    operation: ChooseObjects { .. },
                    ..
                }
            ),
            Self::Selected(..) => matches!(
                instruction,
                Effect {
                    operation: Move { .. },
                    ..
                }
            ),
            Self::Exiled(..) => matches!(
                instruction,
                Effect {
                    operation: Meld { .. },
                    ..
                }
            ),
            Self::Complete { .. } => false,
        }
    }
}

/// An attacking-pair resolution uses the event controller and counts the
/// attacking creatures once. Both life changes share that saved count.
pub(super) fn count_attackers(
    lowering: &mut Lowering,
    scope: &Scope,
    result: u32,
    value: &ir::Expr,
) -> bool {
    if lowering.meld.is_none()
        && scope.resolution == Resolution::Triggered
        && scope.emitter.program_is_empty()
        && !scope.bindings.announces()
        && result != u32::MAX
        && let ir::Expr::CountObjects(objects) = value
        && let ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::AllOf(filters),
        } = objects.as_ref()
        && filters.len() == 2
        && filters
            .iter()
            .any(|f| matches!(f, ir::ObjectFilter::Attacking))
        && filters
            .iter()
            .any(|f| matches!(f, ir::ObjectFilter::CardType(CardType::Creature)))
    {
        lowering.meld = Some(Stage::Attackers(result));
        return true;
    }
    false
}

pub(super) fn life_change(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    amount: &ir::Expr,
    gain: bool,
) -> bool {
    let ir::Expr::BoundValue(id) = amount else {
        return false;
    };
    match (&lowering.meld, players, gain) {
        (
            Some(Stage::Attackers(n)),
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
            false,
        ) if *n == id.0 => lowering.meld = Some(Stage::OpponentsLost(id.0)),
        (
            Some(Stage::OpponentsLost(n)),
            ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            true,
        ) if *n == id.0 => lowering.meld = Some(Stage::ControllerGained),
        _ => return false,
    }
    true
}

pub(super) fn attack_event(ability: Option<&super::NodeAbility>) -> bool {
    let Some(super::NodeAbility::Triggered(node)) = ability else {
        return false;
    };
    let mut expected = super::trigger::spec(
        crate::TriggerEventKind::AttackersDeclared,
        crate::TriggerSubject::Any,
    );
    expected.controller_scope = crate::TriggerControllerScope::SourceController;
    node.trigger.spec == expected
        && node.trigger.alternatives.is_empty()
        && !node.trigger.optional_resolution
        && node.trigger.captures.as_deref() == Some(&[])
}

fn controlled_and_owned(filters: &[ir::ObjectFilter]) -> bool {
    filters.iter().any(|f| {
        matches!(
            f,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    }) && filters.iter().any(|f| {
        matches!(
            f,
            ir::ObjectFilter::OwnedBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    })
}

fn candidate(set: &ir::ObjectSet, qualified: bool, attacking: bool) -> Option<&str> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = set
    else {
        return None;
    };
    if filters.len() != 2 + 2 * usize::from(qualified) + usize::from(attacking)
        || (attacking
            && !filters
                .iter()
                .any(|f| matches!(f, ir::ObjectFilter::Attacking)))
        || (qualified && !controlled_and_owned(filters))
        || !filters
            .iter()
            .any(|f| matches!(f, ir::ObjectFilter::CardType(CardType::Creature)))
    {
        return None;
    }
    filters.iter().find_map(|f| {
        if let ir::ObjectFilter::Name(name) = f {
            Some(name.as_str())
        } else {
            None
        }
    })
}

fn nonempty_set(term: &ir::Condition) -> Option<&ir::ObjectSet> {
    if let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = term
    {
        Some(objects)
    } else {
        None
    }
}

fn attacking_partner(set: &ir::ObjectSet) -> Option<&str> {
    let ir::ObjectSet::Matching {
        objects,
        filter: ir::ObjectFilter::Attacking,
    } = set
    else {
        return None;
    };
    candidate(objects, false, false)
}

fn controls_and_owns_source(term: &ir::Condition) -> bool {
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter: ir::ObjectFilter::AllOf(filters),
    } = term
    else {
        return false;
    };
    filters.len() == 2 && controlled_and_owned(filters)
}

/// The condition establishes who may be selected. The action checks
/// ownership and control again at resolution.
fn eligibility(condition: &ir::Condition, attacking: bool) -> Option<Partner> {
    let ir::Condition::AllOf(terms) = condition else {
        return None;
    };
    let expected = if attacking { 4 } else { 2 };
    if terms.len() != expected || !terms.iter().any(controls_and_owns_source) {
        return None;
    }
    let mut sets = terms.iter().filter_map(nonempty_set);
    let name = sets
        .clone()
        .find_map(|set| candidate(set, true, attacking))?;
    if attacking {
        let attacks = |term: &ir::Condition| {
            matches!(
                term,
                ir::Condition::ObjectMatches {
                    object: ir::ObjectRef::Source,
                    filter: ir::ObjectFilter::Attacking
                }
            )
        };
        if !terms.iter().any(attacks) || sets.find_map(attacking_partner) != Some(name) {
            return None;
        }
    }
    Some(Partner {
        name: name.to_owned(),
        attacking,
    })
}

pub(super) fn observe(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    trigger: &mut super::trigger::NodeTrigger,
) -> bool {
    if trigger.spec.event == crate::TriggerEventKind::StepOrPhase
        && trigger.spec.controller_scope == crate::TriggerControllerScope::SourceController
        && trigger.spec.intervening_condition.is_none()
        && trigger.alternatives.is_empty()
        && trigger.captures.is_none()
        && trigger.spec.additional_events.is_empty()
        && lowering.meld.is_none()
        && let Some(name) = eligibility(condition, false)
    {
        lowering.meld = Some(Stage::Eligible(name));
        trigger.spec.intervening_condition = Some(crate::TriggerConditionSpec::MeldPartners);
        return true;
    }
    false
}

pub(super) fn guarded(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Option<Lowered<()>> {
    let attacking = matches!(lowering.meld, Some(Stage::ControllerGained))
        && scope.resolution == Resolution::Triggered
        && scope.final_step;
    if (!attacking && (scope.resolution != Resolution::Activated || lowering.meld.is_some()))
        || scope.bindings.announces()
        || !otherwise.instructions.is_empty()
        || !scope.emitter.program_is_empty()
    {
        return None;
    }
    lowering.meld = Some(Stage::Eligible(eligibility(condition, attacking)?));
    let previous = std::mem::replace(&mut scope.extent, Extent::Whole);
    let result = lowering.field("then", |lowering| {
        super::body::lower_program(lowering, scope, then)
    });
    scope.extent = previous;
    Some(result)
}

pub(super) fn select(
    lowering: &mut Lowering,
    scope: &mut Scope,
    op: &ir::Operation,
    choice: &super::choose::Choice<'_>,
) -> Lowered<()> {
    if let Some(Stage::Eligible(name)) = lowering.meld.take()
        && let Some(result) = scope.result.filter(|id| *id != u32::MAX)
        && scope.emitter.program_is_empty()
        && !scope.bindings.announces()
        && matches!(choice.player, ir::PlayerRef::AbilityController)
        && choice.constraints.is_empty()
        && matches!(choice.count, ir::Count::AsManyAsCan(ir::Expr::Constant(1)))
        && candidate(choice.objects, false, name.attacking)
            .or_else(|| candidate(choice.objects, true, name.attacking))
            == Some(name.name.as_str())
    {
        lowering.meld = Some(Stage::Selected(name, result));
        return Ok(());
    }
    Err(lowering.refuse(
        "Operation",
        op,
        NodeCapability::Engine("meld outside the fixed exile-and-meld program"),
    ))
}

pub(super) fn exile(
    lowering: &mut Lowering,
    scope: &Scope,
    op: &ir::Operation,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Lowered<()> {
    if let Some(Stage::Selected(name, selected)) = lowering.meld.take()
        && let Some(moved) = scope.result.filter(|id| *id != u32::MAX && *id != selected)
        && let ir::ObjectSet::Union(pair) = objects
        && matches!(pair.as_slice(),[ir::ObjectSet::One(ir::ObjectRef::Source),ir::ObjectSet::Selected(id)] if id.0==selected)
        && matches!(destination,ir::MovementDestination::Exile{visibility:ir::ExileVisibility::FaceUp,arrival} if arrival.counters.is_empty()&&arrival.states.is_empty())
    {
        lowering.meld = Some(Stage::Exiled(name, moved));
        return Ok(());
    }
    Err(lowering.refuse(
        "Operation",
        op,
        NodeCapability::Engine("meld outside the fixed exile-and-meld program"),
    ))
}

pub(super) fn finish(
    lowering: &mut Lowering,
    scope: &mut Scope,
    op: &ir::Operation,
) -> Lowered<()> {
    let invalid = |l: &mut Lowering| {
        l.refuse(
            "Operation",
            op,
            NodeCapability::Engine("meld outside the fixed exile-and-meld program"),
        )
    };
    let Some(Stage::Exiled(partner, moved)) = lowering.meld.take() else {
        return Err(invalid(lowering));
    };
    let ir::Operation::Meld {
        into,
        objects:
            ir::ObjectSet::Transition {
                result,
                phase: ir::ObjectPhase::After,
            },
        entry,
    } = op
    else {
        return Err(invalid(lowering));
    };
    if !scope.final_step
        || result.0 != moved
        || entry.controller.is_some()
        || entry.tapped != partner.attacking
        || !entry.counters.is_empty()
        || if partner.attacking {
            !matches!(
                entry.states.as_slice(),
                [ir::BattlefieldState::Attacking {
                    player: None,
                    or_planeswalker: false
                }]
            )
        } else {
            !entry.states.is_empty()
        }
        || scope.object_choice.is_some()
        || scope.payment.is_some()
        || !scope.emitter.program_is_empty()
    {
        return Err(invalid(lowering));
    }
    let program = if partner.attacking {
        crate::compiler_meld_attack::resolution()
    } else {
        crate::compiler_meld_program::resolution(false, ProgramKind::Resolution)
    };
    for r in &program.parameters {
        scope.emitter.parameter(r.value_type);
    }
    if !scope.emitter.emit_sole_program(program) {
        return Err(invalid(lowering));
    }
    scope.object_choice = Some(crate::compiler_meld_abilities::choice());
    lowering.meld = Some(Stage::Complete {
        partner: partner.name,
        attacking: partner.attacking,
        result: into.clone(),
    });
    Ok(())
}

impl super::LinkInputs {
    pub(crate) fn valid_meld(&self, card: &crate::NormalizedCard) -> bool {
        self.meld.as_ref().is_none_or(|(partner, result)| {
            card.layout == crate::Layout::Meld
                && partner != &card.name
                && card
                    .components
                    .iter()
                    .any(|c| c.kind == crate::ComponentKind::MeldPart && c.name == card.name)
                && card
                    .components
                    .iter()
                    .any(|c| c.kind == crate::ComponentKind::MeldPart && &c.name == partner)
                && card
                    .components
                    .iter()
                    .any(|c| c.kind == crate::ComponentKind::MeldResult && &c.name == result)
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::oracle_node::CompilePath;
    #[test]
    fn meld_exile_uses_the_chosen_part_and_its_transition() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let mut tested = 0;
        for line in
            include_str!("../../../../fixtures/cards/foundation-meld-exemplars.jsonl").lines()
        {
            let mut source: crate::CardSource = serde_json::from_str(line).unwrap();
            if !matches!(
                source.name.as_str(),
                "Graf Rats"
                    | "Gisela, the Broken Blade"
                    | "Hanweir Battlements"
                    | "Mishra, Claimed by Gix"
            ) {
                continue;
            }
            tested += 1;
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(
                path,
                CompilePath::Node,
                "{}: {:?}",
                source.name,
                compiler.audit_nodes(&source)
            );
            let card = result.unwrap();
            let ability = card
                .abilities
                .iter()
                .find(|a| {
                    a.program
                        .required_capabilities
                        .contains(&vizier_rules::Capability::CoreAction(
                            vizier_rules::ActionKind::MeldObjects,
                        ))
                })
                .unwrap();
            assert_eq!(
                ability
                    .spec
                    .resolution_object_choice
                    .as_ref()
                    .unwrap()
                    .maximum,
                1
            );
            assert_eq!(
                ability.program,
                if source.name == "Mishra, Claimed by Gix" {
                    crate::compiler_meld_attack::resolution()
                } else {
                    crate::compiler_meld_program::resolution(false, ability.program.kind)
                }
            );
            if let Some(trigger) = &ability.spec.trigger
                && source.name != "Mishra, Claimed by Gix"
            {
                assert!(matches!(
                    trigger.intervening_condition,
                    Some(crate::TriggerConditionSpec::MeldPartners)
                ));
                assert!(ability.condition_program.is_some());
            }
            if source.name == "Graf Rats" {
                source.oracle_text = Some(
                    source
                        .oracle_text
                        .unwrap()
                        .replace("Chittering Host", "Other Result"),
                );
                assert!(compiler.compile(&source, &rules).is_err());
            }
        }
        assert_eq!(tested, 4);
    }
}
