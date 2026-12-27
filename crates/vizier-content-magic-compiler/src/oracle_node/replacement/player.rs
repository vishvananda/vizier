//! Battlefield player events represented by continuous restrictions.

use oracle_ir_grammar::model::ir;
use vizier_rules::RestrictionKind;

use super::{Lowered, Lowering, NodeAbility, NodeCapability, draw_rule};
use crate::oracle_node::{body as body_owner, mechanic_cast, players, values};

pub(super) fn lower(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    if !lowering.battlefield_only() {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no replacement from outside the battlefield"),
        ));
    }
    let ir::ReplacementEvent::Player {
        event: kind,
        players: recipients,
    } = event
    else {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no replacement of this event as a player event"),
        ));
    };
    if matches!(kind, ir::ReplacedPlayerEvent::DrawInDrawStep) {
        return draw_step(lowering, event, recipients, body);
    }
    if matches!(kind, ir::ReplacedPlayerEvent::BeginDrawStep) {
        return begin_draw_step(lowering, event, recipients, body);
    }
    if matches!(kind, ir::ReplacedPlayerEvent::Draw) {
        if matches!(recipients, ir::PlayerSet::All)
            && let Some(node) = revealed_draw(body)
        {
            return Ok(node);
        }
        if players::is_controller(recipients)
            && let Some(node) = revealed_creature(body)
        {
            return Ok(node);
        }
    }
    if matches!(
        kind,
        ir::ReplacedPlayerEvent::Draw
            | ir::ReplacedPlayerEvent::DrawCards
            | ir::ReplacedPlayerEvent::DrawExceptFirstInDrawStep
    ) {
        return draw_rule::lower(lowering, event, *kind, recipients, body, false);
    }
    if matches!(kind, ir::ReplacedPlayerEvent::RollDice)
        && players::is_controller(recipients)
        && matches!(
            body.instructions.as_slice(),
            [ir::Instruction::Effect {
                operation: ir::Operation::ModifyEvent {
                    change: ir::EventChange::RollExtraDie(ir::DiceIgnore::Lowest),
                },
                ..
            }]
        )
    {
        return Ok(NodeAbility::Static(super::super::NodeStatic {
            contribution: None,
            effects: Vec::new(),
            zones: None,
            program: mechanic_cast::restriction(RestrictionKind::RollExtraDieIgnoreLowest, &[]),
            grant: None,
            additional_costs: Vec::new(),
            event_body: None,
        }));
    }
    // "If a spell or ability would cause its controller to gain life" reads
    // no lifelink gain, and only a loss in its place is run.
    let own_effect = matches!(kind, ir::ReplacedPlayerEvent::GainLifeByEffect);
    if (own_effect || matches!(kind, ir::ReplacedPlayerEvent::GainLife))
        && let Some(each_player) = others_of(recipients)
        && let Some(loses) = others_gain_body(body)
        && (loses || !own_effect)
    {
        return Ok(NodeAbility::Static(super::super::NodeStatic {
            contribution: None,
            effects: Vec::new(),
            zones: None,
            program: mechanic_cast::restriction(
                RestrictionKind::ReplaceLifeGain,
                &[
                    i64::from(each_player),
                    i64::from(loses) + i64::from(own_effect),
                ],
            ),
            grant: None,
            additional_costs: Vec::new(),
            event_body: None,
        }));
    }
    if matches!(kind, ir::ReplacedPlayerEvent::BeginExtraTurn)
        && matches!(
            super::draw_rule::instructions(body),
            super::draw_rule::Instructions { cancels: 1, others } if others.is_empty()
        )
        && let Some(players) = extra_turn_players(recipients)
    {
        return Ok(NodeAbility::Static(super::super::NodeStatic {
            contribution: None,
            effects: Vec::new(),
            zones: None,
            program: mechanic_cast::restriction(
                RestrictionKind::SkipExtraTurns,
                &[players.runtime_tag()],
            ),
            grant: None,
            additional_costs: Vec::new(),
            event_body: None,
        }));
    }
    if matches!(kind, ir::ReplacedPlayerEvent::LoseGame) {
        return super::event_body::lose_game(lowering, event, recipients, body);
    }
    let supported = match kind {
        ir::ReplacedPlayerEvent::GainLife => true,
        ir::ReplacedPlayerEvent::Draw
        | ir::ReplacedPlayerEvent::DrawCards
        | ir::ReplacedPlayerEvent::DrawExceptFirstInDrawStep
        | ir::ReplacedPlayerEvent::DrawInDrawStep
        | ir::ReplacedPlayerEvent::BeginDrawStep
        | ir::ReplacedPlayerEvent::LoseLife
        | ir::ReplacedPlayerEvent::LoseGame
        | ir::ReplacedPlayerEvent::GetEnergy
        | ir::ReplacedPlayerEvent::Mill
        | ir::ReplacedPlayerEvent::Scry
        | ir::ReplacedPlayerEvent::Learn
        | ir::ReplacedPlayerEvent::Proliferate
        | ir::ReplacedPlayerEvent::BeginExtraTurn
        | ir::ReplacedPlayerEvent::RollDice
        | ir::ReplacedPlayerEvent::RollD6
        | ir::ReplacedPlayerEvent::Planeswalk
        | ir::ReplacedPlayerEvent::BeginTurn
        | ir::ReplacedPlayerEvent::FlipCoin
        | ir::ReplacedPlayerEvent::RollPlanarDie
        | ir::ReplacedPlayerEvent::SearchLibrary
        | ir::ReplacedPlayerEvent::PlaneswalkByDie
        | ir::ReplacedPlayerEvent::SetSchemeInMotion
        | ir::ReplacedPlayerEvent::PayLife
        | ir::ReplacedPlayerEvent::GainLifeByEffect
        | ir::ReplacedPlayerEvent::ReduceLifeTotal
        | ir::ReplacedPlayerEvent::UntapPermanents
        | ir::ReplacedPlayerEvent::EmpowerJace => false,
    };
    if !supported || !players::is_controller(recipients) {
        return Err(lowering.refuse("ReplacementEvent", event, super::gaps::player(*kind)));
    }

    // The body owner preserves instruction order and the event amount.
    if matches!(
        body_owner::draw_replacement_facts(body).as_deref(),
        Some([
            DrawReplacementFact::Cancel,
            DrawReplacementFact::DrawControllerEventAmount
        ])
    ) {
        return Ok(NodeAbility::Static(super::super::NodeStatic {
            contribution: None,
            effects: Vec::new(),
            zones: None,
            program: mechanic_cast::restriction(RestrictionKind::ReplaceLifeGainWithDraw, &[]),
            grant: None,
            additional_costs: Vec::new(),
            event_body: None,
        }));
    }

    // The restriction replaces one original gain for its recipient. Interpret
    // each instruction in order and refuse any additional observable work.
    let mut cancelled = false;
    let mut change = None;
    for instruction in &body.instructions {
        if let ir::Instruction::Effect { operation, .. } = instruction {
            if matches!(
                operation,
                ir::Operation::ModifyEvent {
                    change: ir::EventChange::Cancel
                }
            ) && !cancelled
                && change.is_none()
            {
                cancelled = true;
                continue;
            }
            if let ir::Operation::GainLife {
                players: recipient,
                amount,
            } = operation
                && cancelled
                && change.is_none()
                && players::is_controller_or_event_subject(recipient)
                && let Some(replaced) = gain_change(amount)
            {
                change = Some(replaced);
                continue;
            }
            // "You gain twice that much life instead" can change the
            // amount of the gain itself.
            if let ir::Operation::ModifyEvent {
                change: ir::EventChange::SetAmount(amount),
            } = operation
                && !cancelled
                && change.is_none()
                && let Some(replaced) = gain_change(amount)
            {
                change = Some(replaced);
                continue;
            }
        }
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine(
                "no life gain replacement but an added amount, a factor or a draw",
            ),
        ));
    }
    let Some((kind, value)) = change else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine(
                "no life gain replacement but an added amount, a factor or a draw",
            ),
        ));
    };
    let program = mechanic_cast::restriction(kind, &[i64::from(value)]);
    if crate::decode_static_restriction(&program).is_err() {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no stored life gain replacement of this amount"),
        ));
    }
    Ok(NodeAbility::Static(super::super::NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

/// The players but only the controller whose life gain a permanent can
/// replace. The value says whether that is each player.
fn others_of(players: &ir::PlayerSet) -> Option<bool> {
    if matches!(players, ir::PlayerSet::All) {
        Some(true)
    } else if matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        Some(false)
    } else {
        None
    }
}

/// What the player gets in place of the gain: nothing, or the loss of that
/// much life. The value says whether life is lost.
fn others_gain_body(body: &ir::Program) -> Option<bool> {
    let (first, rest) = body.instructions.split_first()?;
    if !matches!(
        first,
        ir::Instruction::Effect {
            operation: ir::Operation::ModifyEvent {
                change: ir::EventChange::Cancel
            },
            ..
        }
    ) {
        return None;
    }
    match rest {
        [] => Some(false),
        [
            ir::Instruction::Effect {
                operation:
                    ir::Operation::LoseLife {
                        players: ir::PlayerSet::One(ir::PlayerRef::EventSubject),
                        amount: ir::Expr::EventAmount,
                    },
                ..
            },
        ] => Some(true),
        _ => None,
    }
}

use super::super::bindings::DrawReplacementFact;

fn begin_draw_step(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    recipients: &ir::PlayerSet,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    use super::super::bindings::DrawReplacementFact as Fact;
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no draw step replacement but the skip for life"),
        )
    };
    if !players::is_controller(recipients) {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no draw step replacement for another player"),
        ));
    }
    let facts = body_owner::draw_replacement_facts(body).ok_or_else(|| refuse(lowering))?;
    let [
        Fact::OptionalControllerAction { result, action },
        Fact::PaymentChoice {
            result: tested,
            paid,
            declined,
        },
    ] = facts.as_slice()
    else {
        return Err(refuse(lowering));
    };
    let [Fact::GainControllerLife(life)] = paid.as_slice() else {
        return Err(refuse(lowering));
    };
    if result != tested || action.as_slice() != [Fact::Cancel] || !declined.is_empty() {
        return Err(refuse(lowering));
    }
    let program =
        mechanic_cast::restriction(RestrictionKind::OptionalSkipDrawStepGainLife, &[*life]);
    if crate::decode_static_restriction(&program).is_err() {
        return Err(refuse(lowering));
    }
    Ok(NodeAbility::Static(super::super::NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

/// A nested cancellation is redundant with the enclosing cancellation.
fn strip_cancel(facts: &[DrawReplacementFact]) -> &[DrawReplacementFact] {
    facts
        .strip_prefix(&[DrawReplacementFact::Cancel])
        .unwrap_or(facts)
}

/// `None` when the body is not this shape.
fn revealed_creature(body: &ir::Program) -> Option<NodeAbility> {
    use crate::oracle_node::bindings::{DrawObject, DrawPlayer, DrawReplacementFact as Fact};
    let facts = body_owner::draw_replacement_facts(body)?;
    let [
        Fact::Cancel,
        Fact::RevealTop {
            result: revealed,
            player: DrawPlayer::Controller,
        },
        Fact::CreatureObservedChoice {
            result: tested,
            matched,
            otherwise,
        },
    ] = facts.as_slice()
    else {
        return None;
    };
    if tested != revealed || strip_cancel(otherwise) != [Fact::DrawControllerOne] {
        return None;
    }
    let [Fact::MoveToOwnersGraveyard(object)] = strip_cancel(matched) else {
        return None;
    };
    if !matches!(object, DrawObject::LibraryTop(DrawPlayer::Controller))
        && !matches!(object, DrawObject::Observed(id) if id == revealed)
    {
        return None;
    }
    let program =
        mechanic_cast::restriction(RestrictionKind::ReplaceDrawWithRevealTopCreature, &[]);
    if crate::decode_static_restriction(&program).is_err() {
        return None;
    }
    Some(NodeAbility::Static(super::super::NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

/// `None` when the body is not this shape.
fn revealed_draw(body: &ir::Program) -> Option<NodeAbility> {
    use crate::oracle_node::bindings::{DrawObject, DrawPlayer, DrawReplacementFact as Fact};
    let facts = body_owner::draw_replacement_facts(body)?;
    let [
        Fact::Cancel,
        Fact::RevealTop {
            result: revealed,
            player: DrawPlayer::EventSubject,
        },
        Fact::OptionalLifePayment {
            result: payment,
            life,
        },
        Fact::PaymentChoice {
            result: tested,
            paid,
            declined,
        },
    ] = facts.as_slice()
    else {
        return None;
    };
    if payment != tested || strip_cancel(declined) != [Fact::DrawEventPlayerOne] {
        return None;
    }
    let [Fact::MoveToOwnersGraveyard(object)] = strip_cancel(paid) else {
        return None;
    };
    if !matches!(object, DrawObject::LibraryTop(DrawPlayer::EventSubject))
        && !matches!(object, DrawObject::Observed(id) if id == revealed)
    {
        return None;
    }
    let program = mechanic_cast::restriction(
        RestrictionKind::ReplaceDrawWithRevealDeniableForLife,
        &[*life],
    );
    if crate::decode_static_restriction(&program).is_err() {
        return None;
    }
    Some(NodeAbility::Static(super::super::NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

fn draw_step(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    recipients: &ir::PlayerSet,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    use crate::oracle_node::bindings::DrawReplacementFact as Fact;
    if !players::is_controller(recipients) {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no draw step replacement for another player"),
        ));
    }
    let facts = body_owner::draw_replacement_facts(body).ok_or_else(|| {
        lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no draw replacement that runs a body"),
        )
    })?;
    let [Fact::Cancel, Fact::Choice(branches)] = facts.as_slice() else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no draw replacement that runs a body"),
        ));
    };
    let [skip, draw] = branches.as_slice() else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no draw replacement that runs a body"),
        ));
    };
    if strip_cancel(skip) != [Fact::ControllerAttackExceptionUntilNextTurn]
        || strip_cancel(draw) != [Fact::DrawControllerOne]
    {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no draw replacement that runs a body"),
        ));
    }
    let program = mechanic_cast::restriction(RestrictionKind::OptionalSkipDrawDuringDrawStep, &[]);
    if crate::decode_static_restriction(&program).is_err() {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no draw replacement that runs a body"),
        ));
    }
    Ok(NodeAbility::Static(super::super::NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

/// The restriction that replaces a gain by more life, with its number.
fn gain_change(amount: &ir::Expr) -> Option<(RestrictionKind, u32)> {
    values::event_amount_increase(amount)
        .map(|added| (RestrictionKind::IncreaseLifeGain, added))
        .or_else(|| {
            values::event_amount_factor(amount)
                .map(|factor| (RestrictionKind::MultiplyLifeGain, factor))
        })
}

/// The players whose extra turns a rule skips: each player, or each opponent.
fn extra_turn_players(
    players: &ir::PlayerSet,
) -> Option<vizier_content_magic::StaticPlayerReference> {
    use vizier_content_magic::StaticPlayerReference;
    match super::prevention::protected_players(players)? {
        vizier_rules::ProtectedPlayers::Each => Some(StaticPlayerReference::EachPlayer),
        vizier_rules::ProtectedPlayers::Opponents => Some(StaticPlayerReference::Opponents),
        vizier_rules::ProtectedPlayers::None
        | vizier_rules::ProtectedPlayers::Controller
        | vizier_rules::ProtectedPlayers::Chosen
        | vizier_rules::ProtectedPlayers::Enchanted => None,
    }
}

#[cfg(test)]
mod draw_tests {
    use super::*;
    use crate::oracle_node::{CompilePath, tests::probe_source};

    #[test]
    fn optional_begin_draw_step_payment_preserves_step_and_life_operands() {
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let source = probe_source(
            "Enchantment",
            "If you would begin your draw step, you may skip that step instead. If you do, you gain 2 life.",
        );
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        assert!(
            card.abilities
                .iter()
                .any(|ability| crate::decode_static_restriction(&ability.program)
                    == Ok(crate::StaticRestriction::OptionalSkipDrawStepGainLife { life: 2 }))
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

        let original = serde_json::json!({"kind":"Replacement","args":{
            "active":"Battlefield", "event":{"Player":{"event":"BeginDrawStep","players":{"kind":"One","args":{"kind":"AbilityController"}}}},
            "body":{"instructions":[
                {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{"player":{"kind":"AbilityController"},"optional":true,"cost":{"parts":[{"PlayerAction":{"player":{"kind":"AbilityController"},"body":{"instructions":[{"kind":"Effect","args":{"result":7,"operation":{"kind":"ModifyEvent","args":{"change":"Cancel"}}}}]}}}]}}}}},
                {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":0},"then":{"instructions":[{"kind":"Effect","args":{"result":8,"operation":{"kind":"GainLife","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Constant","args":2}}}}}]},"otherwise":{"instructions":[]}}}
            ]}
        }});
        for edit in 0..5 {
            let mut value = original.clone();
            if edit == 1 {
                value["args"]["event"]["Player"]["event"] = "Draw".into();
            }
            if edit == 2 {
                value["args"]["body"]["instructions"][1]["args"]["condition"]["args"] = 1.into();
            }
            if edit == 3 {
                value["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["cost"]["parts"]
                    [0]["PlayerAction"]["player"]["kind"] = "EventSubject".into();
            }
            if edit == 4 {
                value["args"]["body"]["instructions"][1]["args"]["then"]["instructions"][0]["args"]
                    ["operation"]["args"]["amount"]["args"] = 0.into();
            }
            let ability: ir::Ability = serde_json::from_value(value).unwrap();
            let result = super::super::lower_replacement(&mut Lowering::default(), &ability);
            if edit == 0 {
                if let Ok(NodeAbility::Static(node)) = result {
                    assert_eq!(
                        crate::decode_static_restriction(&node.program),
                        Ok(crate::StaticRestriction::OptionalSkipDrawStepGainLife { life: 2 })
                    );
                } else {
                    panic!("valid replacement refused");
                }
            } else {
                assert!(result.is_err(), "edit {edit}");
            }
        }
    }

    #[test]
    fn revealed_creature_draw_checks_receipt_and_library_owner() {
        let top = serde_json::json!({"kind":"Take","args":{"count":{"kind":"Constant","args":1},"from":"Top","objects":{"kind":"Zone","args":{"kind":"Card","filter":{"kind":"Any"},"scope":{"Players":{"zone":"Library","players":{"kind":"One","args":{"kind":"AbilityController"}}}}}}}});
        let cancel = serde_json::json!({"kind":"Effect","args":{"result":9,"operation":{"kind":"ModifyEvent","args":{"change":"Cancel"}}}});
        let original = serde_json::json!({"kind":"Replacement","args":{
            "active":"Battlefield","event":{"Player":{"event":"Draw","players":{"kind":"One","args":{"kind":"AbilityController"}}}},
            "body":{"instructions":[cancel.clone(),
                {"kind":"Effect","args":{"result":4,"operation":{"kind":"Reveal","args":{"objects":top.clone()}}}},
                {"kind":"If","args":{"condition":{"kind":"Compare","args":{"left":{"kind":"CountObjects","args":{"kind":"Matching","args":{"objects":{"kind":"Observed","args":4},"filter":{"kind":"CardType","args":"Creature"}}}},"test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}}},
                    "then":{"instructions":[cancel.clone(),{"kind":"Effect","args":{"result":6,"operation":{"kind":"Move","args":{"objects":top,"destination":{"OwnersGraveyard":{"counters":[],"states":[]}},"qualifiers":[]}}}}]},
                    "otherwise":{"instructions":[cancel,{"kind":"Effect","args":{"result":7,"operation":{"kind":"Draw","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Constant","args":1}}}}}]}}}
            ]}
        }});
        for edit in 0..4 {
            let mut value = original.clone();
            if edit == 1 {
                value["args"]["body"]["instructions"][2]["args"]["condition"]["args"]["left"]["args"]
                    ["args"]["objects"]["args"] = 5.into();
            }
            if edit == 2 {
                value["args"]["body"]["instructions"][2]["args"]["condition"]["args"]["left"]["args"]
                    ["args"]["filter"]["args"] = "Artifact".into();
            }
            if edit == 3 {
                value["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["objects"]
                    ["args"]["objects"]["args"]["scope"]["Players"]["players"]["args"]["kind"] =
                    "EventSubject".into();
            }
            let ability: ir::Ability = serde_json::from_value(value).unwrap();
            let result = super::super::lower_replacement(&mut Lowering::default(), &ability);
            if edit == 0 {
                if let Ok(NodeAbility::Static(node)) = result {
                    assert_eq!(
                        crate::decode_static_restriction(&node.program),
                        Ok(crate::StaticRestriction::ReplaceDrawWithRevealTopCreature)
                    );
                } else {
                    panic!("valid creature reveal refused");
                }
            } else {
                assert!(result.is_err(), "edit {edit}");
            }
        }
    }

    #[test]
    fn revealed_draw_payment_normal_catalog_and_operand_refusals() {
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let source = probe_source(
            "Enchantment",
            "Players play with their hands revealed.\nIf a player would draw a card, they reveal it instead. Then any other player may pay 2 life. If a player does, put that card into its owner's graveyard. Otherwise, that player draws a card.",
        );
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        assert!(
            card.abilities
                .iter()
                .all(|ability| ability.spec.active_zones == [crate::AbilityZone::Battlefield])
        );
        assert!(
            card.abilities
                .iter()
                .any(|ability| crate::decode_static_restriction(&ability.program)
                    == Ok(crate::StaticRestriction::RevealedDrawDeniableForLife { life: 2 }))
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

        let top = serde_json::json!({"kind":"Take","args":{"count":{"kind":"Constant","args":1},"from":"Top","objects":{"kind":"Zone","args":{"kind":"Card","filter":{"kind":"Any"},"scope":{"Players":{"zone":"Library","players":{"kind":"One","args":{"kind":"EventSubject"}}}}}}}});
        let cancel = serde_json::json!({"kind":"Effect","args":{"result":9,"operation":{"kind":"ModifyEvent","args":{"change":"Cancel"}}}});
        let original = serde_json::json!({"kind":"Replacement","args":{
            "active":"Battlefield","event":{"Player":{"event":"Draw","players":{"kind":"All"}}},
            "body":{"instructions":[cancel.clone(),
                {"kind":"Effect","args":{"result":4,"operation":{"kind":"Reveal","args":{"objects":top.clone()}}}},
                {"kind":"Effect","args":{"result":5,"operation":{"kind":"BatchOptionalPayments","args":{"binding":0,"declined":null,"opportunities":{"kind":"Constant","args":1},"players":{"kind":"OthersThan","args":{"kind":"EventSubject"}},"cost":{"parts":[{"Life":{"kind":"Constant","args":2}}]}}}}},
                {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":5},
                    "then":{"instructions":[cancel.clone(),{"kind":"Effect","args":{"result":6,"operation":{"kind":"Move","args":{"objects":top,"destination":{"OwnersGraveyard":{"counters":[],"states":[]}},"qualifiers":[]}}}}]},
                    "otherwise":{"instructions":[cancel,{"kind":"Effect","args":{"result":7,"operation":{"kind":"Draw","args":{"players":{"kind":"One","args":{"kind":"EventSubject"}},"amount":{"kind":"Constant","args":1}}}}}]}}}
            ]}
        }});
        for edit in 0..7 {
            let mut value = original.clone();
            if edit == 1 {
                value["args"]["event"]["Player"]["players"] =
                    serde_json::json!({"kind":"One","args":{"kind":"AbilityController"}});
            }
            if edit == 2 {
                value["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["objects"]
                    ["args"]["objects"]["args"]["scope"]["Players"]["zone"] = "Graveyard".into();
            }
            if edit == 3 {
                value["args"]["body"]["instructions"][2]["args"]["operation"]["args"]["opportunities"]
                    ["args"] = 2.into();
            }
            if edit == 4 {
                value["args"]["body"]["instructions"][2]["args"]["operation"]["args"]["cost"]["parts"]
                    [0]["Life"]["args"] = 0.into();
            }
            if edit == 5 {
                value["args"]["body"]["instructions"][3]["args"]["condition"]["args"] = 4.into();
            }
            if edit == 6 {
                value["args"]["body"]["instructions"][3]["args"]["then"]["instructions"][1]["args"]
                    ["operation"]["args"]["objects"] =
                    serde_json::json!({"kind":"Observed","args":3});
            }
            let ability: ir::Ability = serde_json::from_value(value).unwrap();
            let result = super::super::lower_replacement(&mut Lowering::default(), &ability);
            assert_eq!(result.is_ok(), edit == 0, "edit {edit}");
        }
    }

    #[test]
    fn draw_step_choice_normal_catalog_and_operand_refusals() {
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let source = probe_source(
            "Enchantment",
            "If you would draw a card during your draw step, instead you may skip that draw. If you do, until your next turn, you can't be attacked except by creatures with flying and/or islandwalk.",
        );
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        assert!(
            card.abilities
                .iter()
                .all(|ability| ability.spec.active_zones == [crate::AbilityZone::Battlefield])
        );
        assert_eq!(
            crate::decode_static_restriction(&card.abilities[0].program),
            Ok(crate::StaticRestriction::OptionalSkipDrawDuringDrawStep)
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

        let original: serde_json::Value = serde_json::from_str(r#"{"kind":"Replacement","args":{
            "active":"Battlefield", "event":{"Player":{"event":"DrawInDrawStep","players":{"kind":"One","args":{"kind":"AbilityController"}}}},
            "body":{"instructions":[
                {"kind":"Effect","args":{"result":0,"operation":{"kind":"ModifyEvent","args":{"change":"Cancel"}}}},
                {"kind":"Effect","args":{"result":1,"operation":{"kind":"ChooseAction","args":{"actor":{"kind":"One","args":{"kind":"AbilityController"}},"villainous":false,"options":[
                    {"kind":"Program","args":{"instructions":[{"kind":"Effect","args":{"result":2,"operation":{"kind":"CreateContinuousEffect","args":{"source":{"kind":"Source"},"affected":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},"changes":[{"kind":"PlayerRule","args":{"AttackedOnlyBy":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},{"kind":"AnyOf","args":[{"kind":"HasKeyword","args":{"kind":"Flying"}},{"kind":"HasKeyword","args":{"kind":"Landwalk","args":{"kind":"Subtype","args":"Island"}}}]}]}}}],"duration":{"UntilNextTurn":{"kind":"AbilityController"}},"evaluation":"LiveObjects"}}}}]}},
                    {"kind":"Program","args":{"instructions":[{"kind":"Effect","args":{"result":3,"operation":{"kind":"Draw","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Constant","args":1}}}}}]}}
                ]}}}}
            ]}
        }}"#).unwrap();
        for edit in 0..6 {
            let mut value = original.clone();
            if edit == 1 {
                value["args"]["event"]["Player"]["event"] = "Draw".into();
            }
            if edit == 2 {
                value["args"]["event"]["Player"]["players"] = serde_json::json!({"kind":"All"});
            }
            if edit == 3 {
                value["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["villainous"] =
                    true.into();
            }
            if edit == 4 {
                value["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["options"]
                    [0]["args"]["instructions"][0]["args"]["operation"]["args"]["duration"] =
                    "EndOfTurn".into();
            }
            if edit == 5 {
                value["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["options"]
                    [1]["args"]["instructions"][0]["args"]["operation"]["args"]["amount"]["args"] =
                    2.into();
            }
            let ability: ir::Ability = serde_json::from_value(value).unwrap();
            let result = super::super::lower_replacement(&mut Lowering::default(), &ability);
            assert_eq!(result.is_ok(), edit == 0, "edit {edit}");
        }
    }
}
