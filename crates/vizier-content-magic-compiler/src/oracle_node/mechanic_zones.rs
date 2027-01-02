//! Keywords with an origin zone, a linked exile set or a captured value.
use super::{
    NodeAbility, NodeBody, NodePart, NodeTrigger, NodeTriggered, Parameters, TYPE, bare, mana_only,
    mechanic, spec, triggered, triggered_part,
};
use crate::oracle_node::{
    activation,
    context::{Lowered, Lowering, NodeCapability},
    frame::NodeActivated,
    group::PartRole,
    search, vocabulary,
};
use crate::{
    AbilityZone, ActivationSourceDisposition, ActivationTiming, PermanentType, TargetSpecPredicate,
    TriggerEventKind, TriggerSubject,
};
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, DurationKind, ProgramKind};

/// "{X}, where X is its mana value", for the card that has the ability.
fn own_mana_value_x(cost: &ir::Cost) -> bool {
    let [ir::CostPart::ManaWithX { mana, x: Some(x) }] = cost.parts.as_slice() else {
        return false;
    };
    let its = matches!(
        *x,
        ir::Expr::ObjectProperty {
            ref object,
            property: ir::Property::ManaValue,
            ..
        } if matches!(*object, ir::ObjectRef::Source)
    );
    its && matches!(mana.as_slice(), [ir::ManaSymbol::X])
}

fn activated(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
    disposition: ActivationSourceDisposition,
    zone: AbilityZone,
    body: NodeBody,
) -> Lowered<NodeAbility> {
    let Parameters {
        cost: Some(cost),
        amount: None,
        filter: None,
    } = parameters
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("activation mana")));
    };
    let mut activation = activation::empty();
    // "Equal to its mana cost": each card that has the ability pays its own
    // (rules 702.128a and 702.141a).
    if crate::oracle_node::casting_grant::own_mana_cost(cost) {
        activation.dynamic_mana_cost = Some(crate::ActivationManaCost::SourceObjectManaCost);
    } else if own_mana_value_x(cost) {
        activation.dynamic_mana_cost = Some(crate::ActivationManaCost::SourceObjectManaValue);
    } else {
        activation.mana_cost = Some(mana_only(lowering, ability, cost)?);
    }
    activation.source_disposition = disposition;
    activation.zones = Some(vec![zone]);
    activation.timing = ActivationTiming::Sorcery;
    Ok(NodeAbility::Activated(NodeActivated {
        activation,
        body,
        mana_ability: false,
        keyword: None,
        equip: false,
    }))
}

#[derive(Clone, Copy)]
pub(super) enum Copy {
    Embalm,
    Eternalize,
}

/// Both activations exile the source at payment. Its copiable values
/// supply the token at resolution (702.128 and 702.129).
pub(super) fn copy(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
    copy: Copy,
) -> Lowered<NodeAbility> {
    let (program, mut token, syntax, id) = match copy {
        Copy::Embalm => {
            let mut token = crate::compiler_copy_token::creature(0, 0);
            "Embalmed Token".clone_into(&mut token.name);
            token.colors = vec![crate::ManaColor::White];
            token.self_reference_is_creature = true;
            (
                crate::compiler_embalm::program(),
                token,
                "keyword.embalm_mana",
                "card_flow.embalm",
            )
        }
        Copy::Eternalize => {
            let mut token = crate::compiler_copy_token::creature(4, 4);
            token.colors = vec![crate::ManaColor::Black];
            let program = crate::compiler_copy_token::program(
                crate::EffectRecipient::Source,
                ActionKind::InstantiateCopy,
                4,
                4,
                false,
            )
            .expect("source copy");
            (
                program,
                token,
                "keyword.eternalize_mana",
                "card_flow.eternalize",
            )
        }
    };
    token.subtypes.push("Zombie".to_owned());
    let mut body = NodeBody::from_program(program);
    body.tokens.push(token);
    let node = match parameters {
        Parameters {
            cost: Some(cost),
            amount: None,
            filter: None,
        } if !crate::oracle_node::casting_grant::own_mana_cost(cost)
            && !cost
                .parts
                .iter()
                .all(|part| matches!(part, ir::CostPart::Mana(..))) =>
        {
            copy_with_parts(lowering, ability, cost, body)?
        }
        parameters => activated(
            lowering,
            ability,
            parameters,
            ActivationSourceDisposition::Exile,
            AbilityZone::Graveyard,
            body,
        )?,
    };
    let keyword = match copy {
        Copy::Embalm => "Embalm",
        Copy::Eternalize => "Eternalize",
    };
    Ok(mechanic(
        Some(keyword),
        vec![NodePart::new(node, syntax, id)],
    ))
}

/// The activation exiles the source at payment, and its copiable values
/// supply one token for each opponent at resolution (702.141a).
pub(super) fn encore(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let mut body = NodeBody::from_program(vizier_content_magic::encore_program::program());
    body.tokens.push(crate::compiler_myriad::copy_substrate());
    let node = activated(
        lowering,
        ability,
        parameters,
        ActivationSourceDisposition::Exile,
        AbilityZone::Graveyard,
        body,
    )?;
    Ok(mechanic(
        Some("Encore"),
        vec![
            NodePart::new(node, "keyword.encore", "keyword.encore"),
            crate::oracle_node::group::scheduled_part(
                crate::TriggerStep::End,
                vizier_content_magic::mobilize_program::sacrifice_program(),
            ),
        ],
    ))
}

/// A copy activation whose printed cost has a part beside mana (rule 702.129a
/// allows any cost): the parts are paid with the exile of the source.
fn copy_with_parts(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    cost: &ir::Cost,
    body: NodeBody,
) -> Lowered<NodeAbility> {
    let mut activation =
        lowering.field("cost", |lowering| activation::lower_cost(lowering, cost))?;
    if activation.mana_cost.is_none()
        || activation.taps_source
        || activation.untaps_source
        || activation.source_disposition != ActivationSourceDisposition::None
    {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("activation mana")));
    }
    activation.source_disposition = ActivationSourceDisposition::Exile;
    activation.zones = Some(vec![AbilityZone::Graveyard]);
    activation.timing = ActivationTiming::Sorcery;
    Ok(NodeAbility::Activated(NodeActivated {
        activation,
        body,
        mana_ability: false,
        keyword: None,
        equip: false,
    }))
}

/// Transmute compares the revealed card with the discarded source (702.53).
pub(super) fn transmute(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let body = search::to_hand(crate::ResolutionObjectChoiceSpec {
        predicate: TargetSpecPredicate::SourceControllerLibraryCardWithSourceManaValue,
        source_player: crate::TriggerPlayer::AbilityController,
        chooser: crate::TriggerPlayer::AbilityController,
        minimum: 0,
        maximum: 1,
        reveal: true,
    });
    let node = activated(
        lowering,
        ability,
        parameters,
        ActivationSourceDisposition::Discard,
        AbilityZone::Hand,
        body,
    )?;
    Ok(mechanic(
        Some("Transmute"),
        vec![NodePart::new(
            node,
            "keyword.transmute_mana",
            "card_flow.transmute",
        )],
    ))
}

/// Transfigure sacrifices the source as a cost. The search then reads its
/// last known mana value (rules 702.71a and 608.2h).
pub(super) fn transfigure(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let body = search::to_battlefield(crate::ResolutionObjectChoiceSpec {
        predicate: TargetSpecPredicate::SourceControllerLibraryCreatureCardWithSourceManaValue,
        source_player: crate::TriggerPlayer::AbilityController,
        chooser: crate::TriggerPlayer::AbilityController,
        minimum: 0,
        maximum: 1,
        reveal: false,
    });
    let node = activated(
        lowering,
        ability,
        parameters,
        ActivationSourceDisposition::Sacrifice,
        AbilityZone::Battlefield,
        body,
    )?;
    Ok(mechanic(
        Some("Transfigure"),
        vec![NodePart::new(
            node,
            "keyword.transfigure",
            "card_flow.transfigure",
        )],
    ))
}

/// Fortify attaches the Fortification to a land that its controller controls,
/// as a sorcery (rule 702.67a).
pub(super) fn fortify(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let mut body = NodeBody::from_program(crate::oracle_node::attachment::attach_program());
    body.targets = vec![land_you_control()];
    let node = activated(
        lowering,
        ability,
        parameters,
        ActivationSourceDisposition::None,
        AbilityZone::Battlefield,
        body,
    )?;
    Ok(mechanic(
        Some("Fortify"),
        vec![NodePart::new(node, "keyword.fortify", "keyword.fortify")],
    ))
}

fn land_you_control() -> crate::TargetSpec {
    crate::TargetSpec {
        count_binding: crate::TargetCountBinding::Fixed,
        minimum: 1,
        maximum: 1,
        predicate: TargetSpecPredicate::PermanentCharacteristics {
            required_types: vec![PermanentType::Land],
            required_supertypes: Vec::new(),
            required_subtypes: Vec::new(),
            required_keywords: Vec::new(),
            required_colors: Vec::new(),
            excluded_types: Vec::new(),
            excluded_colors: Vec::new(),
            excluded_supertypes: Vec::new(),
            excluded_subtypes: Vec::new(),
            excluded_keywords: Vec::new(),
            controller: crate::TargetSpecControllerRelation::SourceController,
            owner: crate::TargetSpecOwnerRelation::Any,
            nontoken: false,
            attacking: None,
            exclude_source: false,
            comparisons: Vec::new(),
        },
        distinct: true,
        chooser: crate::TargetChooser::AbilityController,
    }
}

pub(super) fn champion(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    use crate::AbilityLinkRole;
    use vizier_content_magic::champion_program;
    let Parameters {
        cost: None,
        amount: None,
        filter: Some(filter),
    } = parameters
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("champion qualifier")));
    };
    let predicate = vocabulary::type_or_subtype_union(filter).ok_or_else(|| {
        lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Slot("permanent alternatives"),
        )
    })?;
    let mut enters = spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    enters.to_zone = Some(AbilityZone::Battlefield);
    let mut leaves = spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    leaves.from_zone = Some(AbilityZone::Battlefield);
    let mut entry = triggered(enters, vec![], champion_program::entry(), vec![], None);
    let NodeAbility::Triggered(t) = &mut entry else {
        unreachable!()
    };
    t.body.object_choice = Some(Box::new(crate::compiler_champion::resolution_choice(
        predicate,
    )));
    let departure = triggered(leaves, vec![], champion_program::leave(), vec![], None);
    let mut a = NodePart::new(entry, "keyword.champion", "keyword.champion_entry");
    a.role = PartRole::Linked(AbilityLinkRole::Exiler);
    let mut b = NodePart::new(departure, "keyword.champion", "keyword.champion_leave");
    b.role = PartRole::Linked(AbilityLinkRole::LinkedReference);
    Ok(mechanic(Some("Champion"), vec![a, b]))
}

pub(super) fn melee(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    bare(lowering, ability, parameters)?;
    let resolution = vizier_content_magic::melee::resolution(
        ProgramKind::TriggerResolution,
        DurationKind::UntilEndOfTurn,
    );
    let contribution =
        crate::compiler_continuous_effect::captured_power_toughness_contribution_at_capture(
            resolution.captures[0],
        );
    let node = triggered(
        spec(TriggerEventKind::AttackersDeclared, TriggerSubject::Source),
        vec![],
        resolution,
        vec![contribution],
        None,
    );
    let mut part = NodePart::new(
        node,
        "keyword.opponents_attacked_pump",
        "keyword.opponents_attacked_pump",
    );
    part.duration = Some(crate::EffectDuration::UntilEndOfTurn);
    Ok(mechanic(Some("Melee"), vec![part]))
}

/// Recover: while the card is in its owner's graveyard, another creature
/// that is put there from the battlefield offers the payment. Paying returns
/// the card to the hand; declining exiles it (rule 702.59a).
pub(super) fn recover(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let Parameters {
        cost: Some(cost),
        amount: None,
        filter: None,
    } = parameters
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("keyword parameter")));
    };
    // A cost of life is offered by the program; mana by the payment stage.
    let life = matches!(cost.parts.as_slice(), [ir::CostPart::Life(..)]);
    let mut trigger = spec(TriggerEventKind::ZoneChange, TriggerSubject::Any);
    trigger.from_zone = Some(AbilityZone::Battlefield);
    trigger.to_zone = Some(AbilityZone::Graveyard);
    trigger.observation_condition =
        Some(crate::TriggerObservationCondition::ToSourceControllersZone);
    trigger.object_filter = Some(TargetSpecPredicate::PermanentTypes(vec![
        PermanentType::Creature,
    ]));
    // The ability does not function until the card is in the graveyard.
    trigger.exclude_source = true;
    let body = if life {
        NodeBody::from_program(crate::oracle_node::recover_life::program(lowering, cost)?)
    } else {
        let mana = mana_only(lowering, ability, cost)?;
        trigger.resolution_payment = Some(crate::ResolutionPaymentSpec {
            cost: crate::ResolutionPaymentCostSpec::Fixed(mana),
            payer: crate::TriggerPlayer::AbilityController,
            effect_on: crate::ResolutionPaymentOutcome::Paid,
            repetition: crate::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        });
        let mut body =
            NodeBody::from_program(graveyard_move(crate::ZoneMoveDestination::OwnerHand));
        // Exile is one shared region (rule 406.1).
        body.payment_alternate = Some(graveyard_move(crate::ZoneMoveDestination::SharedRegion {
            region: vizier_rules::RegionKind::Exile,
            placement: crate::ZoneMovePlacement::Top,
        }));
        body
    };
    let node = NodeAbility::Triggered(Box::new(NodeTriggered {
        condition: None,
        trigger: NodeTrigger::single(trigger, false),
        body,
        zones: Some(vec![AbilityZone::Graveyard]),
    }));
    Ok(mechanic(
        Some("Recover"),
        vec![triggered_part(
            node,
            Vec::new(),
            None,
            "keyword.recover",
            "recover.pay_or_exile",
        )],
    ))
}

/// Move the source card out of its graveyard, if it is still that object.
fn graveyard_move(destination: crate::ZoneMoveDestination) -> vizier_rules::Program {
    let mut program = crate::compiler_resolution_movement::move_source(destination)
        .expect("a graveyard card moves to its owner's hand or to exile");
    program.kind = ProgramKind::TriggerResolution;
    program
        .required_capabilities
        .insert(vizier_rules::Capability::TargetValidation);
    program.operations.insert(
        0,
        vizier_rules::Operation::ValidateTarget {
            target: vizier_rules::Register::new(0, vizier_rules::ValueType::Target),
            target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
        },
    );
    program
}

#[cfg(test)]
mod mana_value_cost_tests {
    use crate::oracle_node::CompilePath;

    fn compiles(number: &str) -> bool {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"93438939-3909-4e59-bfe4-760ec73eb57d", "name":"Generic Fixer",
            "layout":"normal", "mana_cost":"{2}", "type_line":"Creature — Lizard",
            "keywords":[], "power":"1", "toughness":"1",
            "oracle_text":format!("Each creature card in your graveyard has encore {{X}}, where X is its {number}.")
        }))
        .unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        path == CompilePath::Node && card.is_ok()
    }

    /// The payment reads the mana value of the card, and no other number.
    #[test]
    fn an_encore_cost_of_x_is_the_mana_value_of_the_card() {
        assert!(compiles("mana value"));
        assert!(!compiles("power"));
    }
}
