//! Bind the independently lowered operands of a player's optional action.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::bindings::{Extent, Resolution, Scope};
use super::super::context::{AbilityOrigin, Lowered, Lowering, NodeCapability};

#[derive(Clone, Copy, Debug)]
pub(in crate::oracle_node) enum Choice {
    Start,
    Selected(u32),
    Controlled,
}

pub(super) fn lower(lowering: &mut Lowering, scope: &mut Scope, op: &ir::Operation) -> Lowered<()> {
    let ir::Operation::PlayersDo {
        players,
        any_one,
        optional,
        once_each_turn,
        body,
        otherwise,
    } = op
    else {
        return Err(lowering.refuse("Operation", op, NodeCapability::Lowering));
    };
    if *once_each_turn {
        let own = matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        ) && !*any_one
            && *optional
            && otherwise.is_empty();
        return once(lowering, scope, op, own.then_some(body));
    }
    let [ir::Operand::Program(program)] = body.as_slice() else {
        let gap = NodeCapability::Engine("an action of several players beside its operands");
        return Err(lowering.refuse("Operation", op, gap));
    };
    if *any_one && *optional && otherwise.is_empty() && !chooses_objects(program) {
        return chosen_offer(lowering, scope, op, players, program);
    }
    if !matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) || !*any_one
        || !*optional
        || !otherwise.is_empty()
        || scope.resolution != Resolution::Triggered
        || scope.extent != Extent::Step
        || !scope.final_step
        || scope.player_control_choice.is_some()
        || scope.unpaid_opponent_control
    {
        let gap = NodeCapability::Engine("an offer to other players outside a control choice");
        return Err(lowering.refuse("Operation", op, gap));
    }
    scope.player_control_choice = Some(Choice::Start);
    let result = lowering.field("body", |lowering| {
        super::super::body::lower_program(lowering, scope, program)
    });
    let choice = scope.player_control_choice.take();
    result?;
    if !matches!(choice, Some(Choice::Controlled)) {
        return Err(lowering.refuse(
            "Operation",
            op,
            NodeCapability::Binding("opponent control choice"),
        ));
    }
    scope.unpaid_opponent_control = true;
    Ok(())
}

/// Whether the body begins with a choice of objects by the accepting player,
/// which the control offer to opponents lowers.
fn chooses_objects(program: &ir::Program) -> bool {
    matches!(
        program.instructions.first(),
        Some(ir::Instruction::Effect {
            operation: ir::Operation::ChooseObjects { .. },
            ..
        })
    )
}

/// "Another player of your choice may [act]." The controller names the player
/// on resolution (rule 608.2d), and that player accepts or declines.
fn chosen_offer(
    lowering: &mut Lowering,
    scope: &mut Scope,
    op: &ir::Operation,
    players: &ir::PlayerSet,
    program: &ir::Program,
) -> Lowered<()> {
    let among = matches!(
        players,
        ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController)
            | ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    );
    if !among
        || !matches!(
            scope.resolution,
            Resolution::Spell | Resolution::Activated | Resolution::Triggered
        )
        || scope.loop_player.is_some()
        || scope.acting_player.is_some()
    {
        let gap = NodeCapability::Engine("an offer to other players outside a control choice");
        return Err(lowering.refuse("Operation", op, gap));
    }
    let chosen = super::super::chosen::ask_among(lowering, scope, ("Operation", op), players)?;
    let accepted = super::super::flow::accepted_payment::ask(scope, chosen);
    scope.emitter.open_block();
    scope.acting_player = Some(chosen);
    let result = lowering.field("body", |lowering| {
        super::super::body::lower_program(lowering, scope, program)
    });
    scope.acting_player = None;
    let operations = scope.emitter.close_block();
    scope.emitter.push(super::super::flow::conditional(
        accepted,
        false,
        operations,
        Vec::new(),
    ));
    result
}

/// "You may [act]. Do this only once each turn." (rule 603.2h).
fn once(
    lowering: &mut Lowering,
    scope: &mut Scope,
    op: &ir::Operation,
    body: Option<&Vec<ir::Operand>>,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering, gap| {
        Err(lowering.refuse("Operation", op, NodeCapability::Engine(gap)))
    };
    let Some([ir::Operand::Program(program)]) = body.map(Vec::as_slice) else {
        return refuse(lowering, "a once-each-turn action of another player");
    };
    // The mark belongs to one ability of its source. A granted ability can
    // have several instances, which share a definition.
    if scope.resolution != Resolution::Triggered
        || lowering.origin == AbilityOrigin::Granted
        || scope.loop_player.is_some()
        || scope.acting_player.is_some()
    {
        return refuse(
            lowering,
            "a once-each-turn mark of a granted or repeated ability",
        );
    }
    if let [
        ir::Instruction::Effect {
            operation: ir::Operation::CopyOnStack { object, .. },
            ..
        },
    ] = program.instructions.as_slice()
        && super::super::flow::copies_observed(scope, object)
        && scope.emitter.body_is_empty()
        && !scope.optional_resolution
        && scope.final_step
    {
        return lowering.field("body", |lowering| {
            super::super::flow::once_each_turn_copy(lowering, scope, program)
        });
    }
    match lowering.field("body", |lowering| {
        super::super::flow::once_each_turn(lowering, scope, program)
    }) {
        Some(result) => result,
        None => refuse(
            lowering,
            "no possibility test of this once-each-turn action",
        ),
    }
}

pub(super) fn choose(
    lowering: &mut Lowering,
    scope: &mut Scope,
    op: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::ChooseObjects {
        player,
        objects,
        count,
        constraints,
    } = op
    else {
        return Err(lowering.refuse("Operation", op, NodeCapability::Lowering));
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects
    else {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Slot("opponent control candidates"),
        ));
    };
    let creature = filters
        .iter()
        .filter(|f| matches!(f, ir::ObjectFilter::CardType(CardType::Creature)))
        .count();
    let controller = filters
        .iter()
        .filter(|f| {
            matches!(
                f,
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                    ir::PlayerRef::AbilityController
                ))
            )
        })
        .count();
    if !matches!(scope.player_control_choice, Some(Choice::Start))
        || !matches!(player, ir::PlayerRef::Acting)
        || !matches!(count, ir::Count::AsManyAsCan(ir::Expr::Constant(1)))
        || !constraints.is_empty()
        || filters.len() != 2
        || creature != 1
        || controller != 1
    {
        return Err(lowering.refuse(
            "Operation",
            op,
            NodeCapability::Slot("opponent control selection"),
        ));
    }
    let result = scope.result.ok_or_else(|| {
        lowering.refuse("Operation", op, NodeCapability::Binding("selection result"))
    })?;
    scope.player_control_choice = Some(Choice::Selected(result));
    Ok(())
}

pub(super) fn control(
    lowering: &mut Lowering,
    scope: &mut Scope,
    op: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::CreateContinuousEffect {
        source,
        affected,
        changes,
        duration,
        evaluation,
    } = op
    else {
        return Err(lowering.refuse("Operation", op, NodeCapability::Lowering));
    };
    let Some(Choice::Selected(selected)) = scope.player_control_choice else {
        return Err(lowering.refuse("Operation", op, NodeCapability::Binding("selected object")));
    };
    if !matches!(source, ir::ObjectRef::Source)
        || !matches!(affected, ir::EffectSubjects::Objects(ir::ObjectSet::Selected(result)) if result.0 == selected)
        || !matches!(
            changes.as_slice(),
            [ir::Change::SetController(ir::PlayerRef::Acting)]
        )
        || !matches!(
            duration,
            ir::Duration::WhileOnBattlefield(ir::ObjectRef::Source)
        )
        || !matches!(evaluation, ir::EffectEvaluation::Snapshot)
    {
        return Err(lowering.refuse(
            "Operation",
            op,
            NodeCapability::Slot("opponent control effect"),
        ));
    }
    scope.player_control_choice = Some(Choice::Controlled);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::CompilePath;

    fn action() -> serde_json::Value {
        serde_json::from_str(r#"{"kind":"PlayersDo","args":{
            "players":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}},
            "any_one":true,"optional":true,"once_each_turn":false,"otherwise":[],
            "body":[{"kind":"Program","args":{"instructions":[
                {"kind":"Effect","args":{"result":1,"operation":{"kind":"ChooseObjects","args":{
                    "player":{"kind":"Acting"},"count":{"AsManyAsCan":{"kind":"Constant","args":1}},"constraints":[],
                    "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[
                        {"kind":"CardType","args":"Creature"},
                        {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}
                    ]}}}
                }}}},
                {"kind":"Effect","args":{"result":2,"operation":{"kind":"CreateContinuousEffect","args":{
                    "source":{"kind":"Source"},"affected":{"Objects":{"kind":"Selected","args":1}},
                    "changes":[{"kind":"SetController","args":{"kind":"Acting"}}],
                    "duration":{"WhileOnBattlefield":{"kind":"Source"}},"evaluation":"Snapshot"
                }}}}
            ]}}]
        }}"#).unwrap()
    }

    fn accepts(json: serde_json::Value) -> bool {
        let op: ir::Operation = serde_json::from_value(json).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            extent: Extent::Step,
            final_step: true,
            ..Scope::default()
        };
        lower(&mut Lowering::default(), &mut scope, &op).is_ok()
    }

    #[test]
    fn player_action_binds_selected_object_and_rejects_changed_operands() {
        assert!(accepts(action()));
        let mut wrong_result = action();
        wrong_result["args"]["body"][0]["args"]["instructions"][1]["args"]["operation"]["args"]["affected"]
            ["Objects"]["args"] = 7.into();
        assert!(!accepts(wrong_result));
        let mut mandatory = action();
        mandatory["args"]["optional"] = false.into();
        assert!(!accepts(mandatory));
        let mut wrong_controller = action();
        wrong_controller["args"]["body"][0]["args"]["instructions"][1]["args"]["operation"]["args"]
            ["changes"][0]["args"]["kind"] = "AbilityController".into();
        assert!(!accepts(wrong_controller));
    }

    #[test]
    fn infernal_denizen_unavailable_payment_has_typed_control_program() {
        let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"2f33aced-c737-4b3c-ba25-aff7b340c2d7","name":"Infernal Denizen","layout":"normal","mana_cost":"{7}{B}","type_line":"Creature — Demon","oracle_text":"At the beginning of your upkeep, sacrifice two Swamps. If you can't, tap this creature, and an opponent may gain control of a creature you control of their choice for as long as this creature remains on the battlefield.\n{T}: Gain control of target creature for as long as this creature remains on the battlefield.","power":"5","toughness":"7"}"#).unwrap();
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
        let ability = card
            .abilities
            .iter()
            .find(|a| a.spec.trigger.is_some())
            .unwrap();
        let payment = ability
            .spec
            .trigger
            .as_ref()
            .unwrap()
            .resolution_payment
            .as_ref()
            .unwrap();
        assert!(
            matches!(&payment.cost, crate::ResolutionPaymentCostSpec::MoveSelectedPermanents { mandatory: true, minimum: 2, maximum: 2, selection, .. }
            if selection.permanent_types == [crate::PermanentType::Land] && selection.required_subtypes == ["Swamp"])
        );
        assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
        assert_eq!(
            crate::decode_static_operation(&ability.continuous_programs[0]),
            Ok(crate::StaticOperation::SetCapturedController {
                target_capture: 0,
                controller_capture: 1
            })
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let trigger = catalog
            .abilities
            .iter()
            .find(|a| a.resolution_payment.is_some())
            .unwrap();
        let program = catalog
            .program(trigger.programs.resolution.unwrap())
            .unwrap();
        assert_eq!(
            *program,
            vizier_content_magic::upkeep_opponent_control_program::program()
        );
        assert_eq!(
            vizier_content_magic::upkeep_opponent_control_program::sacrifice_cost(
                &catalog, trigger
            )
            .unwrap()
            .0,
            2
        );
    }
}
