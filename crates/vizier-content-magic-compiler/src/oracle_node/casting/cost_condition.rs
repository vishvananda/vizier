//! "This spell costs {N} less to cast if <condition>" for any condition that
//! the shared condition frame or object predicate can state (rule 601.2f).
//!
//! The ability keeps one typed restriction with the amount. Its condition is
//! a read-only program of the ability, which the engine runs for the caster as
//! the total cost is determined. A target condition runs the same kind of
//! program once for each announced target.

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;
use oracle_ir_grammar::model::visit::{Visitor, VisitorMut, Walk, WalkMut};
use vizier_content_magic::{ColoredCostReduction, CostTargetRole};
use vizier_rules::{Operation, Program, ProgramKind, RestrictionKind};

use super::{
    Lowered, Lowering, NodeAbility, NodeCapability, NodeStatic, TYPE, rule, self_reduction,
};
use crate::gather::Gather as _;
use crate::oracle_node::bindings::{Bindings, Scope};
use crate::oracle_node::condition_frame::{self, Frame};
use crate::oracle_node::{filter, flow};

const SLOT: &str = "cost reduction condition";

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    condition: &ir::Condition,
    amount: u32,
    colored: Option<ColoredCostReduction>,
) -> Lowered<NodeAbility> {
    let mut target_role = CostTargetRole::Permanent;
    let (program, kind, syntax, mechanic) = if let ir::Condition::TargetsMatch {
        object: ir::ObjectRef::Source,
        kind: target_kind,
        filter,
    } = condition
        && let Some(role) = match target_kind {
            ir::ObjectKind::Permanent => Some(CostTargetRole::Permanent),
            ir::ObjectKind::Spell => Some(CostTargetRole::Spell),
            ir::ObjectKind::Card => Some(CostTargetRole::Card),
            ir::ObjectKind::Any if matches!(filter, ir::ObjectFilter::TargetsAny(_)) => {
                Some(CostTargetRole::StackObject)
            }
            ir::ObjectKind::Any | ir::ObjectKind::Ability => None,
        } {
        target_role = role;
        (
            target_program(lowering, condition, filter)?,
            RestrictionKind::SelfSpellCostReductionIfTargetMatches,
            "static.conditional_target_cost",
            "cost.reduction.self_if_target_matches",
        )
    } else {
        // Only a scan that can count the spell changes, so every other
        // condition keeps its program.
        let rewritten = counts_the_spell(lowering, condition)
            .then(|| leaving_the_spell_out(lowering, condition));
        let reads_spell = rewritten.as_ref().is_some_and(|(_, scan)| *scan);
        let condition = rewritten.as_ref().map_or(condition, |(changed, _)| changed);
        if rewritten.is_some() && counts_the_spell(lowering, condition) {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("cost reduction counted before the spell leaves its zone"),
            ));
        }
        let program = lowering.field("condition", |lowering| {
            condition_frame::lower_before_cast(
                lowering,
                condition,
                Frame {
                    slot: SLOT,
                    general: true,
                    source: false,
                    subject_is_source: false,
                    step_player: false,
                    event_object: false,
                    event_object_present: false,
                    live: false,
                    event_spell: false,
                    source_attacked: false,
                },
                reads_spell,
            )
        })?;
        (
            program,
            RestrictionKind::SelfSpellCostReductionIfCondition,
            "static.conditional_cost",
            "cost.reduction.self_if_condition",
        )
    };
    let operands = [i64::from(amount)]
        .into_iter()
        .chain(target_role.operand())
        .gather::<Vec<_>>();
    Ok(stated(
        syntax,
        mechanic,
        self_reduction(kind, &operands, colored),
        &program,
    ))
}

/// "This spell costs {N} more to cast if it targets" a quality (rule 601.2f).
/// The same target program qualifies an increase.
pub(super) fn lower_increase(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    object_kind: &ir::ObjectKind,
    object_filter: &ir::ObjectFilter,
    amount: u32,
) -> Lowered<NodeAbility> {
    let role = match object_kind {
        ir::ObjectKind::Permanent => CostTargetRole::Permanent,
        ir::ObjectKind::Spell => CostTargetRole::Spell,
        ir::ObjectKind::Card => CostTargetRole::Card,
        ir::ObjectKind::Any | ir::ObjectKind::Ability => {
            return Err(lowering.refuse("Condition", condition, NodeCapability::Slot(SLOT)));
        }
    };
    let program = target_program(lowering, condition, object_filter)?;
    let operands = [i64::from(amount)]
        .into_iter()
        .chain(role.operand())
        .gather::<Vec<_>>();
    let restriction = self_reduction(
        RestrictionKind::SelfSpellCostIncreaseIfTargetMatches,
        &operands,
        None,
    );
    Ok(stated(
        "static.conditional_target_cost",
        "cost.increase.self_if_target_matches",
        restriction,
        &program,
    ))
}

/// The static ability that holds one restriction and its condition.
fn stated(
    syntax: &'static str,
    mechanic: &'static str,
    restriction: Program,
    program: &Program,
) -> NodeAbility {
    let mut lowered = rule(
        syntax,
        mechanic,
        NodeAbility::Static(NodeStatic {
            contribution: None,
            grant: None,
            effects: Vec::new(),
            program: restriction,
            zones: None,
            additional_costs: Vec::new(),
            event_body: None,
        }),
    );
    if let NodeAbility::Group(group) = &mut lowered {
        for part in &mut group.parts {
            part.condition = Some(program.clone());
        }
    }
    lowered
}

/// This count is admitted only for the actual permanent target of a self-cost
/// condition. Other filters still pass through the existing shared refusal.
fn target_controller_graveyard_count(filter: &ir::ObjectFilter) -> Option<(&ir::Comparison, i64)> {
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return None;
    };
    if parts.len() != 2
        || !parts
            .iter()
            .any(|part| matches!(part, ir::ObjectFilter::CardType(CardType::Creature)))
    {
        return None;
    }
    let (binding, condition) = parts.iter().find_map(|part| {
        if let ir::ObjectFilter::ControlledBy(ir::PlayerSet::Matching { binding, condition }) = part
        {
            Some((binding, condition))
        } else {
            None
        }
    })?;
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(value),
            },
    } = condition.as_ref()
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
            },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::Any,
    } = objects.as_ref()
    else {
        return None;
    };
    (player.0 == binding.0).then_some((comparison, *value))
}

/// A program that accepts one announced target: its parameters are the target
/// and the caster. The target is a live object (rule 601.2c), so every atom
/// of the shared predicate can be read.
fn target_program(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    object_filter: &ir::ObjectFilter,
) -> Lowered<Program> {
    let mut scope = Scope::default();
    scope.emitter.read_only();
    scope.bindings = Bindings::with_source();
    let Some(candidate) = scope.source_object() else {
        return Err(lowering.refuse("Condition", condition, NodeCapability::Slot(SLOT)));
    };
    let caster = scope.controller();
    let selection = lowering.field("filter", |lowering| {
        if matches!(
            condition,
            ir::Condition::TargetsMatch {
                object: ir::ObjectRef::Source,
                kind: ir::ObjectKind::Permanent,
                ..
            }
        ) && let Some((comparison, value)) = target_controller_graveyard_count(object_filter)
        {
            Ok(filter::Filter {
                predicate: Some(vizier_rules::ObjectPredicate::All(vec![
                    vizier_rules::ObjectPredicate::CardTypes(
                        crate::PermanentType::Creature.runtime_bit(),
                    ),
                    vizier_rules::ObjectPredicate::Compare {
                        number: vizier_rules::ObjectNumber::ControllerGraveyardCardCount,
                        comparison: filter::fixed_comparison(lowering, comparison)?,
                        value,
                    },
                ])),
                ..filter::Filter::default()
            })
        } else {
            filter::lower_reading(
                lowering,
                &mut scope,
                filter::Reads {
                    stack: matches!(
                        condition,
                        ir::Condition::TargetsMatch {
                            object: ir::ObjectRef::Source,
                            kind: ir::ObjectKind::Any | ir::ObjectKind::Spell,
                            ..
                        }
                    ),
                    on_stack: matches!(
                        condition,
                        ir::Condition::TargetsMatch {
                            object: ir::ObjectRef::Source,
                            kind: ir::ObjectKind::Any | ir::ObjectKind::Spell,
                            ..
                        }
                    ),
                    ..filter::Reads::default()
                },
                object_filter,
            )
        }
    })?;
    // The first parameter is the candidate, so no atom can read the source.
    let readable = selection.zone.is_none()
        && scope.emitter.body_is_empty()
        && selection
            .inputs
            .iter()
            .all(|input| matches!(input, filter::Input::Controller | filter::Input::Subtype(_)));
    let Some(predicate) = selection.predicate.filter(|_| readable) else {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Slot("targeted object condition"),
        ));
    };
    let holds = flow::object_matches(lowering, &mut scope, candidate, predicate, selection.inputs)?;
    scope.emitter.push(flow::conditional(
        holds,
        false,
        Vec::new(),
        vec![Operation::Fail { code: 1 }],
    ));
    let program = scope.emitter.finish(ProgramKind::TriggerCondition);
    if program.parameters != [candidate, caster] || !program.captures.is_empty() {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Slot("condition parameters"),
        ));
    }
    Ok(program)
}

/// The condition with the spell left out of every scan that can count it, and
/// whether it had such a scan. The spell is on the stack when its cost is
/// determined.
fn leaving_the_spell_out(lowering: &Lowering, condition: &ir::Condition) -> (ir::Condition, bool) {
    let mut rewritten = condition.clone();
    let mut leave = LeaveSpellOut(SpellReads::new(lowering));
    rewritten.walk_mut(&mut leave);
    (rewritten, leave.0.counted)
}

struct LeaveSpellOut<'a>(SpellReads<'a>);

impl VisitorMut for LeaveSpellOut<'_> {
    fn condition(&mut self, condition: &mut ir::Condition) -> bool {
        Visitor::condition(&mut self.0, condition)
    }

    fn object_set_end(&mut self, set: &mut ir::ObjectSet) {
        if let ir::ObjectSet::Zone { scope, filter, .. } = set
            && self.0.can_hold_the_spell(scope)
            && !self.0.excludes(filter)
        {
            self.0.counted = true;
            let printed = std::mem::replace(filter, ir::ObjectFilter::Any);
            *filter = ir::ObjectFilter::AllOf(vec![
                printed,
                ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::SameObject(
                    ir::ObjectRef::Source,
                ))),
            ]);
        }
    }
}

/// Whether the condition can count the spell itself in a zone it is cast from.
/// The spell has left that zone when its cost is determined (rules 601.2a and
/// 601.2f), but the engine moves it only as the casting completes. A count is
/// exact when its filter can never match the spell.
fn counts_the_spell(lowering: &Lowering, condition: &ir::Condition) -> bool {
    let mut reads = SpellReads::new(lowering);
    condition.walk(&mut reads);
    reads.counted
}

struct SpellReads<'a> {
    card_types: Option<&'a [CardType]>,
    /// Loop bindings that only ever name an opponent of the caster.
    opponents: Vec<u32>,
    counted: bool,
}

impl<'a> SpellReads<'a> {
    fn new(lowering: &'a Lowering) -> Self {
        Self {
            card_types: lowering
                .printed_face
                .as_ref()
                .map(|face| face.card_types.as_slice()),
            opponents: Vec::new(),
            counted: false,
        }
    }

    fn opponent(&self, player: &ir::PlayerRef) -> bool {
        matches!(player, ir::PlayerRef::Bound(binding) if self.opponents.contains(&binding.0))
    }

    fn opponents(&self, players: &ir::PlayerSet) -> bool {
        if let ir::PlayerSet::One(player) = players {
            return self.opponent(player);
        }
        matches!(
            players,
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
        )
    }

    /// Whether the zones of a scan can be where the spell is cast from.
    fn can_hold_the_spell(&self, scope: &ir::ZoneScope) -> bool {
        let (zone, others) = match scope {
            ir::ZoneScope::Shared(zone) => (zone, false),
            ir::ZoneScope::Players { zone, players } => (zone, self.opponents(players)),
        };
        let cast_from = match zone {
            ir::EventZone::Battlefield => false,
            ir::EventZone::Graveyard
            | ir::EventZone::Hand
            | ir::EventZone::Library
            | ir::EventZone::Exile
            | ir::EventZone::Stack
            | ir::EventZone::Command
            | ir::EventZone::Ante
            | ir::EventZone::Outside
            | ir::EventZone::PlanarDeck => true,
        };
        cast_from && !others
    }

    /// Whether a card with the spell's types can never match the filter.
    fn excludes(&self, filter: &ir::ObjectFilter) -> bool {
        if let ir::ObjectFilter::Not(other) = filter
            && matches!(
                other.as_ref(),
                ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
            )
        {
            return true;
        }
        if let ir::ObjectFilter::CardType(kind) = filter {
            return self.card_types.is_some_and(|types| {
                !types
                    .iter()
                    .any(|own| std::mem::discriminant(own) == std::mem::discriminant(kind))
            });
        }
        if let ir::ObjectFilter::AllOf(parts) = filter {
            return parts.iter().any(|part| self.excludes(part));
        }
        if let ir::ObjectFilter::AnyOf(parts) = filter {
            return !parts.is_empty() && parts.iter().all(|part| self.excludes(part));
        }
        false
    }
}

impl Visitor for SpellReads<'_> {
    fn condition(&mut self, condition: &ir::Condition) -> bool {
        if let ir::Condition::ExistsPlayer {
            players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
            binding,
            ..
        } = condition
        {
            self.opponents.push(binding.0);
        }
        true
    }

    fn object_set(&mut self, set: &ir::ObjectSet) -> bool {
        if let ir::ObjectSet::Zone { scope, filter, .. } = set
            && self.can_hold_the_spell(scope)
            && !self.excludes(filter)
        {
            self.counted = true;
        }
        true
    }

    fn expr(&mut self, expr: &ir::Expr) -> bool {
        if let ir::Expr::PlayerNumber {
            player,
            number: ir::PlayerNumber::CardsInHand,
        } = expr
            && !self.opponent(player)
        {
            self.counted = true;
        }
        if let ir::Expr::AmongPlayers {
            players,
            number: ir::PlayerNumber::CardsInHand,
            ..
        } = expr
            && !self.opponents(players)
        {
            self.counted = true;
        }
        true
    }
}

#[cfg(test)]
mod controller_graveyard_cost_tests {
    use super::*;
    use vizier_rules::{IntegerComparison, ObjectNumber, ObjectPredicate};

    fn input() -> serde_json::Value {
        serde_json::json!({"kind":"AllOf", "args":[
            {"kind":"CardType","args":"Creature"},
            {"kind":"ControlledBy","args":{"kind":"Matching","args":{
                "binding":7,"condition":{"kind":"Compare","args":{
                    "left":{"kind":"CountObjects","args":{"kind":"Zone","args":{
                        "scope":{"Players":{"zone":"Graveyard","players":{"kind":"One","args":{"kind":"Bound","args":7}}}},
                        "kind":"Card","filter":{"kind":"Any"}}}},
                    "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":8}}}
                }}
            }}}
        ]})
    }

    #[test]
    fn only_self_cost_target_receives_the_graveyard_count() {
        let json = input();
        let filter: ir::ObjectFilter = serde_json::from_value(json.clone()).unwrap();
        let condition = ir::Condition::TargetsMatch {
            object: ir::ObjectRef::Source,
            kind: ir::ObjectKind::Permanent,
            filter: filter.clone(),
        };
        assert!(
            filter::lower_reading(
                &mut Lowering::default(),
                &mut Scope::default(),
                filter::Reads::default(),
                &filter
            )
            .is_err(),
            "ordinary/static filters remain refused"
        );
        let program = target_program(&mut Lowering::default(), &condition, &filter).unwrap();
        let expected = ObjectPredicate::All(vec![
            ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit()),
            ObjectPredicate::Compare {
                number: ObjectNumber::ControllerGraveyardCardCount,
                comparison: IntegerComparison::GreaterThanOrEqual,
                value: 8,
            },
        ]);
        assert!(program.operations.iter().any(|operation| matches!(operation,
            Operation::SelectMatching { predicate, inputs, .. } if *predicate == expected && inputs.is_empty())));
        let mut wrong = json;
        wrong["args"][1]["args"]["args"]["binding"] = serde_json::json!(8);
        let wrong: ir::ObjectFilter = serde_json::from_value(wrong).unwrap();
        assert!(target_program(&mut Lowering::default(), &condition, &wrong).is_err());
    }
}

#[cfg(test)]
#[test]
fn printed_domination_display_roundtrips_the_actual_count_condition() {
    let source: crate::CardSource =
        serde_json::from_str(include_str!("domination_display_source.jsonl").trim()).unwrap();
    assert_eq!(source.oracle_id, "fdac480b-03b5-4ece-b42a-e6928b609419");
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, crate::oracle_node::CompilePath::Node);
    let bytes =
        crate::artifact::encode_structured_fixture_artifact(vec![result.unwrap()], &ruleset)
            .unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    assert!(
        pack.catalog
            .abilities
            .iter()
            .any(|ability| ability.display.is_some())
    );
    let text = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id)
        .plain_text(&pack.catalog)
        .unwrap();
    assert!(
        text.contains(
            "targets a creature whose controller has eight or more cards in their graveyard"
        ),
        "{text:?}"
    );
    assert!(
        text.contains("Gain control of target creature with mana value X"),
        "{text:?}"
    );
    assert!(!text.contains("qualifying permanent"), "{text:?}");
}

#[cfg(test)]
#[test]
fn nested_stack_target_cost_condition_keeps_permanent_predicate() {
    let condition: ir::Condition = serde_json::from_str(r#"{"args":{"filter":{"args":{"args":{"args":{"filter":{"args":[{"args":"Creature","kind":"CardType"},{"args":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"ControlledBy"},{"args":{"property":"Power","test":{"args":{"comparison":"GreaterOrEqual","value":{"args":7,"kind":"Constant"}},"kind":"Compare"}},"kind":"Property"}],"kind":"AllOf"},"kind":"Permanent","scope":{"Shared":"Battlefield"}},"kind":"Zone"},"kind":"Objects"},"kind":"TargetsAny"},"kind":"Any","object":{"kind":"Source"}},"kind":"TargetsMatch"}"#).unwrap();
    let ir::Condition::TargetsMatch { filter, .. } = &condition else {
        panic!("target condition")
    };
    let program = target_program(&mut Lowering::default(), &condition, filter).unwrap();
    let debug = format!("{:?}", program.operations);
    assert!(debug.contains("TargetsPermanent("), "{debug}");
    assert!(debug.contains("ControlledBy("), "{debug}");
    assert!(debug.contains("CardTypes("), "{debug}");
    assert!(debug.contains("GreaterThanOrEqual"), "{debug}");
    assert_eq!(CostTargetRole::StackObject.operand(), Some(3));
    let encoded = self_reduction(
        RestrictionKind::SelfSpellCostReductionIfTargetMatches,
        &[7, 3],
        None,
    );
    assert!(matches!(
        vizier_content_magic::decode_static_cost_modifier(&encoded),
        Ok(
            vizier_content_magic::StaticCostModifier::SelfSpellReductionIfTargetMatches {
                generic: 7,
                target: CostTargetRole::StackObject,
                ..
            }
        )
    ));
    let unknown = self_reduction(
        RestrictionKind::SelfSpellCostReductionIfTargetMatches,
        &[7, 255],
        None,
    );
    assert!(vizier_content_magic::decode_static_cost_modifier(&unknown).is_err());
}

#[cfg(test)]
#[test]
fn printed_nested_stack_target_cost_renders_the_actual_condition() {
    let line = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../vizier-magic/tests/printed_recipient_roots/not_of_this_world.jsonl"
    ))
    .lines()
    .next()
    .unwrap();
    let source: crate::CardSource = serde_json::from_str(line).unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, crate::oracle_node::CompilePath::Node);
    let bytes =
        crate::artifact::encode_structured_fixture_artifact(vec![result.unwrap()], &ruleset)
            .unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    let text = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id)
        .plain_text(&pack.catalog)
        .unwrap();
    assert!(
        text.contains(
            "spell or ability that targets a creature you control with power 7 or greater"
        ),
        "{text:?}"
    );
    assert!(!text.contains("qualifying spell or ability"), "{text:?}");
}
