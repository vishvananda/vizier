use super::*;

fn event(players: ir::PlayerSet) -> ir::EventSpec {
    ir::EventSpec::Discard {
        players,
        cards: ir::ObjectFilter::Any,
        source_only: false,
        grouping: ir::DiscardGrouping::Card,
        kind: ir::DiscardKind::Any,
    }
}

#[test]
fn discard_scope_uses_the_player_whose_hand_the_card_left() {
    for (players, scope) in [
        (
            ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            TriggerControllerScope::SourceController,
        ),
        (
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
            TriggerControllerScope::OpponentOfSourceController,
        ),
        (ir::PlayerSet::All, TriggerControllerScope::Any),
    ] {
        let trigger = lower_event(&mut Lowering::default(), &event(players)).unwrap();
        assert_eq!(trigger.spec.controller_scope, scope);
        assert_eq!(trigger.spec.subject, TriggerSubject::Any);
        assert!(trigger.observes_discard());
        assert_eq!(trigger.spec.from_zone, Some(AbilityZone::Hand));
        assert_eq!(trigger.spec.to_zone, None);
        assert_eq!(
            trigger.spec.zone_change_reason,
            ZoneChangeReasonFilter::Discard
        );
    }
}

#[test]
fn distinct_discard_requirements_are_not_silently_dropped() {
    let mut cycling = event(ir::PlayerSet::All);
    let mut source = cycling.clone();
    let mut caused = cycling.clone();
    if let ir::EventSpec::Discard { kind, .. } = &mut cycling {
        *kind = ir::DiscardKind::Cycling;
    }
    if let ir::EventSpec::Discard { source_only, .. } = &mut source {
        *source_only = true;
    }
    if let ir::EventSpec::Discard { kind, .. } = &mut caused {
        *kind = ir::DiscardKind::CausedBy(ir::ObjectFilter::Any);
    }
    let repeated = ir::EventSpec::AnyOf(vec![event(ir::PlayerSet::All), event(ir::PlayerSet::All)]);
    let observed = lower_event(&mut Lowering::default(), &cycling).unwrap();
    assert_eq!(
        observed.spec.zone_change_reason,
        ZoneChangeReasonFilter::Cycling
    );
    assert_eq!(observed.spec.controller_scope, TriggerControllerScope::Any);
    assert!(!observed.observes_discard());
    // A single discard can satisfy both arms. Never double-trigger for it.
    let overlap = ir::EventSpec::AnyOf(vec![cycling, event(ir::PlayerSet::All)]);
    for other in [overlap, source, caused, repeated] {
        assert!(lower_event(&mut Lowering::default(), &other).is_err());
    }
}

#[test]
fn cycling_the_source_requires_its_controller_and_hand_incarnation() {
    let mut source = event(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    if let ir::EventSpec::Discard {
        kind, source_only, ..
    } = &mut source
    {
        *kind = ir::DiscardKind::Cycling;
        *source_only = true;
    }
    let mut lowering = Lowering::default();
    lowering.zones = Some(vec![AbilityZone::Graveyard]);
    assert!(lower_event(&mut lowering, &source).is_err());
    // "When you cast or cycle this spell" states no zones for this half.
    assert!(lower_event(&mut Lowering::default(), &source).is_ok());
    let mut lowering = Lowering::default();
    lowering.zones = Some(vec![AbilityZone::Hand]);
    let trigger = lower_event(&mut lowering, &source).unwrap();
    assert_eq!(trigger.spec.subject, TriggerSubject::Source);
    assert_eq!(
        trigger.spec.zone_change_reason,
        ZoneChangeReasonFilter::Cycling
    );
    assert_eq!(trigger.spec.from_zone, Some(AbilityZone::Hand));
    assert!(trigger.spec.to_zone.is_none());
    if let ir::EventSpec::Discard { players, .. } = &mut source {
        *players = ir::PlayerSet::All;
    }
    assert!(lower_event(&mut lowering, &source).is_err());
}

#[test]
fn a_discarded_card_query_binds_only_the_controllers_discard_in_the_graveyard() {
    use crate::oracle_node::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Enchantment",
        "Whenever you discard a card, exile that card from your graveyard.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(
        card.abilities[0].program,
        vizier_content_magic::discarded_card_exile::program()
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert!(vizier_content_magic::discarded_card_exile::is_ability(
        &catalog,
        &catalog.abilities[0]
    ));

    for players in [
        ir::PlayerSet::All,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
    ] {
        let trigger = lower_event(&mut Lowering::default(), &event(players)).unwrap();
        assert!(trigger.controller_discard().is_none());
    }
}

#[test]
fn filtered_discard_offers_the_captured_card_in_the_controllers_graveyard() {
    use crate::oracle_node::{CompilePath, tests::probe_source};
    use vizier_rules::{ActionKind, Operation, RegionKind, SelectorKind, ValueType};

    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = probe_source(
        "Enchantment",
        "Whenever you discard a nonland card, you may cast it from your graveyard.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = &catalog.abilities[0];
    let trigger = ability.trigger.as_ref().unwrap();
    assert_eq!(trigger.zone_change_reason, ZoneChangeReasonFilter::Discard);
    assert_eq!(
        trigger.controller_scope,
        TriggerControllerScope::SourceController
    );
    assert_eq!(trigger.subject, TriggerSubject::Any);
    assert!(trigger.object_filter.is_some());
    assert_eq!(
        trigger.captures,
        [crate::TriggerCapture::ZoneChangeSuccessor]
    );
    let program = catalog
        .program(ability.programs.resolution.unwrap())
        .unwrap();
    let parameter = |kind| {
        *program
            .parameters
            .iter()
            .find(|p| p.value_type == kind)
            .unwrap()
    };
    let controller = parameter(ValueType::Player);
    let captured = parameter(ValueType::Object);
    let mut graveyard = None;
    let mut single = None;
    let mut selected = None;
    let mut offered = None;
    for op in &program.operations {
        if let Operation::ResolveRegion {
            kind: RegionKind::Graveyard,
            owner: Some(owner),
            out,
        } = op
        {
            assert_eq!(*owner, controller);
            graveyard = Some(*out);
        }
        if let Operation::AsObjectSet { input, out } = op {
            assert_eq!(*input, captured);
            single = Some(*out);
        }
        if let Operation::Select {
            selector: SelectorKind::ObjectsInSetInRegion,
            maximum: 1,
            inputs,
            out,
        } = op
        {
            assert_eq!(inputs.as_slice(), [single.unwrap(), graveyard.unwrap()]);
            selected = Some(*out);
        }
        if let Operation::ApplyAction {
            kind: ActionKind::OfferPlays,
            inputs,
            ..
        } = op
        {
            assert_eq!(inputs[0], controller);
            assert!(offered.replace(inputs[1]).is_none());
        }
    }
    assert_eq!(offered.unwrap(), selected.unwrap());
}

#[test]
fn only_single_controller_discards_can_supply_the_offered_card() {
    let mut observed = event(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    if let ir::EventSpec::Discard { cards, .. } = &mut observed {
        *cards = ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::CardType(CardType::Land)));
    }
    let lower = |event: &ir::EventSpec| lower_event(&mut Lowering::default(), event).unwrap();
    assert!(lower(&observed).controller_discard().is_some());
    let mut grouped = observed.clone();
    if let ir::EventSpec::Discard { grouping, .. } = &mut grouped {
        *grouping = ir::DiscardGrouping::Player;
    }
    assert!(lower(&grouped).controller_discard().is_none());
    if let ir::EventSpec::Discard { players, .. } = &mut observed {
        *players = ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController);
    }
    assert!(lower(&observed).controller_discard().is_none());
}

#[test]
fn discard_card_binding_keeps_the_cause_and_does_not_target() {
    use crate::oracle_node::{frame::NodeAbility, tests::audit};
    let text = "When a spell or ability an opponent controls causes you to discard this card, return it to your hand.";
    let nodes = audit("Creature", text);
    let Some(NodeAbility::Triggered(node)) = &nodes[0].lowered else {
        panic!("discarded source: {nodes:?}");
    };
    assert_eq!(node.trigger.spec.subject, TriggerSubject::Source);
    assert_eq!(
        node.trigger.spec.observation_condition,
        Some(TriggerObservationCondition::CausedByOpponent)
    );
    assert_eq!(
        node.trigger.captures.as_deref(),
        Some([crate::TriggerCapture::ZoneChangeSuccessor].as_slice())
    );
    assert!(node.body.targets.is_empty());
    assert!(node.body.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::Query {
            kind: vizier_rules::QueryKind::ObjectInRegion,
            ..
        }
    )));
}

#[test]
fn discard_card_binding_supplies_a_copy_parameter_after_payment() {
    use crate::oracle_node::{frame::NodeAbility, tests::audit};
    use vizier_rules::{Operation, ProposalKind, ValueType};

    let text = "Whenever you discard a creature card, you may pay {2}{U}. If you do, create a tapped token that's a copy of that card, except it's a 4/4 black Zombie.";
    let nodes = audit("Creature", text);
    let Some(NodeAbility::Triggered(node)) = &nodes[0].lowered else {
        panic!("copy of discarded card: {nodes:?}");
    };
    assert!(node.trigger.spec.object_filter.is_some());
    assert_eq!(
        node.trigger.captures.as_deref(),
        Some([crate::TriggerCapture::ZoneChangeSuccessor].as_slice())
    );
    assert!(node.body.targets.is_empty());
    let payment = node.body.payment.as_ref().unwrap();
    assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
    let program = &node.body.program;
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::CreateTokenCopy,
            inputs,
        } if matches!(inputs.as_slice(), [card, _, _, _, tapped]
            if card.value_type == ValueType::Object
                && program.parameters.contains(card)
                && tapped.value_type == ValueType::Bool)
    )));
}

#[test]
fn discard_card_binding_keeps_the_filter_and_refuses_a_group() {
    let mut one = event(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    if let ir::EventSpec::Discard { cards, .. } = &mut one {
        *cards = ir::ObjectFilter::CardType(CardType::Creature);
    }
    let mut trigger = lower_event(&mut Lowering::default(), &one).unwrap();
    assert!(trigger.spec.object_filter.is_some());
    assert!(trigger.controller_discard().is_some());
    trigger.captures = Some(vec![crate::TriggerCapture::DiscardingPlayer]);
    assert!(trigger.controller_discard().is_none());
    if let ir::EventSpec::Discard { grouping, .. } = &mut one {
        *grouping = ir::DiscardGrouping::Player;
    }
    let group = lower_event(&mut Lowering::default(), &one).unwrap();
    assert!(group.controller_discard().is_none());
}

fn sacrifice_event(objects: ir::ObjectFilter) -> ir::EventSpec {
    ir::EventSpec::Player {
        event: ir::PlayerEvent::Sacrifices,
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        objects: Some(objects),
    }
}

#[test]
fn source_sacrifice_draw_tracks_the_departure_and_sacrificing_player() {
    use crate::oracle_node::{CompilePath, tests::probe_source};
    use vizier_rules::{Operation, ProposalKind};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Enchantment",
        "When you sacrifice this enchantment, draw two cards.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.subject, TriggerSubject::Source);
    assert_eq!(trigger.from_zone, Some(AbilityZone::Battlefield));
    assert_eq!(trigger.to_zone, None);
    assert_eq!(
        trigger.zone_change_reason,
        ZoneChangeReasonFilter::Sacrifice
    );
    assert_eq!(
        trigger.controller_scope,
        TriggerControllerScope::SourceController
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn sacrifice_filters_the_departing_permanent_and_its_previous_controller() {
    for (objects, subject, filter) in [
        (ir::ObjectFilter::Any, TriggerSubject::Any, None),
        (
            ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            TriggerSubject::Source,
            None,
        ),
        (
            ir::ObjectFilter::CardType(CardType::Creature),
            TriggerSubject::Any,
            Some(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ])),
        ),
    ] {
        let trigger = lower_event(&mut Lowering::default(), &sacrifice_event(objects)).unwrap();
        assert_eq!(trigger.spec.from_zone, Some(AbilityZone::Battlefield));
        assert_eq!(trigger.spec.to_zone, None);
        assert_eq!(trigger.spec.subject, subject);
        assert_eq!(
            trigger.spec.controller_scope,
            TriggerControllerScope::SourceController
        );
        assert_eq!(trigger.spec.object_filter, filter);
        assert_eq!(
            trigger.spec.zone_change_reason,
            ZoneChangeReasonFilter::Sacrifice
        );
    }
}

#[test]
fn only_disjoint_discard_and_sacrifice_origins_can_share_a_trigger() {
    let sacrifice = sacrifice_event(ir::ObjectFilter::Any);
    let discard = event(ir::PlayerSet::All);
    let separate = ir::EventSpec::AnyOf(vec![discard.clone(), sacrifice.clone()]);
    let triggers = lower_event(&mut Lowering::default(), &separate).unwrap();
    assert_eq!(triggers.alternatives.len(), 1);
    for repeated in [discard, sacrifice] {
        let overlap = ir::EventSpec::AnyOf(vec![separate.clone(), repeated]);
        assert!(lower_event(&mut Lowering::default(), &overlap).is_err());
    }
}

#[test]
fn day_and_night_are_game_designations() {
    let change = |players| ir::EventSpec::Player {
        event: ir::PlayerEvent::DayNightChanges,
        players,
        objects: None,
    };
    let trigger = lower_event(&mut Lowering::default(), &change(ir::PlayerSet::All)).unwrap();
    assert_eq!(trigger.spec.event, TriggerEventKind::DayNightChanged);
    assert_eq!(trigger.spec.controller_scope, TriggerControllerScope::Any);
    assert!(
        lower_event(
            &mut Lowering::default(),
            &change(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
        .is_err()
    );
}

#[test]
fn the_first_land_condition_selects_the_later_play_observer() {
    let land = |players| ir::EventSpec::Player {
        event: ir::PlayerEvent::PlaysLand,
        players,
        objects: Some(ir::ObjectFilter::CardType(CardType::Land)),
    };
    let controller = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    let mut lowering = Lowering::default();
    let mut observed = lower_event(&mut lowering, &land(controller)).unwrap();
    assert_eq!(
        observed.spec.observation_condition,
        Some(TriggerObservationCondition::CardPlayed)
    );
    assert!(
        intervening(
            &mut lowering,
            &ir::Condition::ItsNeitherDayNorNight,
            Some(&mut observed)
        )
        .is_err()
    );
    let not_first = ir::Condition::ObjectMatches {
        object: ir::ObjectRef::EventSubject,
        filter: ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::State(
            ir::ObjectState::FirstLandPlayedThisTurn,
        ))),
    };
    let program = intervening(&mut lowering, &not_first, Some(&mut observed)).unwrap();
    assert!(program.is_none());
    assert!(observed.spec.observation_condition.is_none());
    // Any player's play keeps its own observer beside another event.
    let mixed = ir::EventSpec::AnyOf(vec![land(ir::PlayerSet::All), event(ir::PlayerSet::All)]);
    let mut either = lower_event(&mut Lowering::default(), &mixed).unwrap();
    assert_eq!(either.spec.event, TriggerEventKind::LandPlayed);
    assert_eq!(either.spec.controller_scope, TriggerControllerScope::Any);
    assert_eq!(
        either.spec.observation_condition,
        Some(TriggerObservationCondition::CardPlayed)
    );
    let [discard] = either.alternatives.as_slice() else {
        panic!("one discard observer");
    };
    assert_eq!(discard.event, TriggerEventKind::ZoneChange);
    assert_eq!(discard.controller_scope, TriggerControllerScope::Any);
    assert_eq!(discard.from_zone, Some(AbilityZone::Hand));
    assert_eq!(discard.zone_change_reason, ZoneChangeReasonFilter::Discard);
    // The later-play condition belongs to one observer of your plays.
    assert!(intervening(&mut lowering, &not_first, Some(&mut either)).is_err());
}

#[test]
fn change_observers_require_their_own_active_zone() {
    let day = ir::EventSpec::Player {
        event: ir::PlayerEvent::DayNightChanges,
        players: ir::PlayerSet::All,
        objects: None,
    };
    let land = ir::EventSpec::Player {
        event: ir::PlayerEvent::PlaysLand,
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        objects: Some(ir::ObjectFilter::CardType(CardType::Land)),
    };
    // The collectors of day and night and of a sacrifice also read cards in
    // graveyards (rule 113.6k). Those of the other two events do not.
    for (event, graveyard) in [
        (day, true),
        (land, false),
        (sacrifice_event(ir::ObjectFilter::Any), true),
        (event(ir::PlayerSet::All), false),
    ] {
        let mut lowering = Lowering::default();
        let _ = lowering.zones.replace(vec![AbilityZone::Battlefield]);
        assert!(lower_event(&mut lowering, &event).is_ok());
        lowering.zones = Some(vec![AbilityZone::Graveyard]);
        assert_eq!(lower_event(&mut lowering, &event).is_ok(), graveyard);
        // No collector reads an observer of both zones.
        lowering.zones = Some(vec![AbilityZone::Battlefield, AbilityZone::Graveyard]);
        assert!(lower_event(&mut lowering, &event).is_err());
    }
}

#[test]
fn discarding_player_is_a_capture_and_cannot_substitute_for_other_zone_changes() {
    use crate::oracle_node::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Enchantment",
        "Whenever an opponent discards a card, that player loses 2 life.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let mut catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = &catalog.abilities[0];
    assert!(ability.targets.is_empty());
    let trigger = ability.trigger.as_ref().unwrap();
    assert!(trigger.captures_discarding_player());
    assert_eq!(trigger.captures, [crate::TriggerCapture::DiscardingPlayer]);
    let mut other = trigger.clone();
    other.from_zone = Some(AbilityZone::Battlefield);
    catalog.abilities[0].trigger = Some(other);
    assert!(vizier_content_magic::validate_catalog(&catalog, &linked).is_err());
}
