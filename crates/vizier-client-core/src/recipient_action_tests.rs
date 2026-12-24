use super::*;
use action::simulation_action::Kind;
use mtg::typed_decision::Request;
use vizier_protocol::vizier::analysis::v8 as action;

#[path = "recipient_action_choice_tests.rs"]
mod choices;

fn bytes(kind: Kind) -> Vec<u8> {
    action::SimulationAction {
        player: 1,
        kind: Some(kind),
    }
    .encode_to_vec()
}

fn kernel_with(request: Option<Request>, offers: Vec<mtg::ActionOffer>) -> ClientKernel {
    try_kernel_with(request, offers).unwrap()
}

fn try_kernel_with(
    request: Option<Request>,
    offers: Vec<mtg::ActionOffer>,
) -> Result<ClientKernel, crate::KernelError> {
    let mut kernel = connected();
    let mut view = view();
    let client = view.client.as_mut().unwrap();
    // Client-boundary fixtures bind visible identities; the real-WASM test
    // separately proves actions against a legal production position.
    client.players[0].hand = [9, 11, 17]
        .map(|value| mtg::VisibleCard {
            handle: Some(core::ViewHandle { value }),
            definition: Some(mtg::CardDefinitionId { value: 1 }),
            owner: Some(core::PlayerId { value: 1 }),
            lineage: value,
            ..mtg::VisibleCard::default()
        })
        .to_vec();
    client.players[0].hand_size = 3;
    client.actions = offers;
    if let Some(request) = request {
        client.decision = Some(mtg::TypedDecision {
            decision: Some(core::DecisionId { value: 71 }),
            decision_revision: 4,
            subject: Some(core::PlayerId { value: 1 }),
            authority: Some(core::PlayerId { value: 1 }),
            cancelable: !matches!(
                request,
                Request::TriggerOrder(_)
                    | Request::Proliferate(_)
                    | Request::ValueChoice(_)
                    | Request::TextWordSubstitution(_)
                    | Request::DamageInterception(_)
            ),
            prompt: "Choose".into(),
            request: Some(request),
        });
        view.decision_parent = Some(core::ClientCommandId {
            value: (1 << 62) + 31,
        });
    }
    kernel.ingest_server_frame(&frame(2, &view))?;
    Ok(kernel)
}

fn offer(kind: mtg::VisibleActionKind, source: Option<u64>) -> mtg::ActionOffer {
    let mut offer = client_state(4, 4_000_001).actions.remove(0);
    offer.kind = kind as i32;
    offer.source = source.map(|value| core::ViewHandle { value });
    // Labels deliberately supply no semantic matching information.
    offer.label = "unrelated display label".into();
    offer
}

fn action_intent() -> UiIntent {
    UiIntent::TakeAction {
        offer_id: 4_000_001,
        objects: vec![],
        player: None,
        blocks: vec![],
        bands: vec![],
        damage_assignments: vec![],
    }
}

fn same_command(mut kernel: ClientKernel, kind: Kind, expected: UiIntent) {
    let mut ui = kernel.clone();
    let actual = kernel.apply_recipient_action(2, &bytes(kind)).unwrap();
    let expected = ui.apply_intent(expected).unwrap();
    assert_eq!(sent_envelope(&actual), sent_envelope(&expected));
    assert_eq!(delivery_tests::delivery(&sent_envelope(&actual)), Some(2));
    assert_eq!(
        kernel.checkpoint_json().unwrap(),
        ui.checkpoint_json().unwrap()
    );
}

fn rejects(kernel: &mut ClientKernel, delivery: u64, bytes: &[u8]) {
    let before = kernel.checkpoint_json().unwrap();
    let model = kernel.model().clone();
    assert!(kernel.apply_recipient_action(delivery, bytes).is_err());
    assert_eq!(kernel.checkpoint_json().unwrap(), before);
    assert_eq!(kernel.model(), &model);
}

#[test]
fn binds_every_ordinary_action_to_the_ui_offer_path() {
    use mtg::VisibleActionKind as Offer;
    for (kind, offer_kind, source) in [
        (Kind::PlayLand(9), Offer::PlayLand, Some(9)),
        (Kind::Cast(9), Offer::CastSpell, Some(9)),
        (Kind::PlayBackFace(9), Offer::PlayBackFace, Some(9)),
        (
            Kind::Pass(action::EmptyAction {}),
            Offer::PassPriority,
            None,
        ),
        (
            Kind::Keep(action::EmptyAction {}),
            Offer::KeepOpeningHand,
            None,
        ),
        (
            Kind::Mulligan(action::EmptyAction {}),
            Offer::Mulligan,
            None,
        ),
    ] {
        same_command(
            kernel_with(None, vec![offer(offer_kind, source)]),
            kind,
            action_intent(),
        );
    }
    let mut mana = offer(Offer::ActivateManaAbility, Some(9));
    mana.ability_ordinal = Some(2);
    mana.mana_kind = Some(mtg::ManaKind::Green as i32);
    same_command(
        kernel_with(None, vec![mana]),
        Kind::ActivateMana(action::ManaAction {
            source: 9,
            ordinal: 2,
            mana: Some(mtg::ManaKind::Green as i32),
            mana_combination: None,
            triggered_mana: None,
            sacrifice: None,
            counters_removed: None,
        }),
        action_intent(),
    );
    let mut ability = offer(Offer::ActivateAbility, Some(9));
    ability.ability_ordinal = Some(2);
    same_command(
        kernel_with(None, vec![ability]),
        Kind::ActivateAbility(action::AbilityAction {
            source: 9,
            ordinal: 2,
        }),
        action_intent(),
    );
    let mut special = offer(Offer::TakeSpecialAction, None);
    special.effect_handle = Some(7);
    same_command(
        kernel_with(None, vec![special]),
        Kind::ActivateSpecialMana(7),
        action_intent(),
    );
}

#[test]
fn preserves_combat_objects_and_damage_order() {
    let mut attack = offer(mtg::VisibleActionKind::DeclareAttackers, None);
    attack.object_candidates = [9, 11].map(|value| core::ViewHandle { value }).to_vec();
    attack.player_candidates = vec![core::PlayerId { value: 2 }];
    let mut expected = action_intent();
    if let UiIntent::TakeAction {
        objects, player, ..
    } = &mut expected
    {
        *objects = vec![11, 9];
        *player = Some(2);
    }
    same_command(
        kernel_with(None, vec![attack]),
        Kind::Attack(action::AttackAction {
            attacker_defenders: Vec::new(),
            attackers: vec![11, 9],
            defender: 2,
        }),
        expected,
    );
    let mut block = offer(mtg::VisibleActionKind::DeclareBlockers, None);
    block.object_candidates = vec![core::ViewHandle { value: 9 }];
    let mut expected = action_intent();
    if let UiIntent::TakeAction { blocks, .. } = &mut expected {
        *blocks = vec![crate::intent::BlockInput {
            blocker: 9,
            attacker: 11,
        }];
    }
    same_command(
        kernel_with(None, vec![block]),
        Kind::Block(action::BlockAction {
            assignments: vec![action::SimulationBlocker {
                blocker: 9,
                attacker: 11,
            }],
        }),
        expected,
    );
    let damage = offer(mtg::VisibleActionKind::AssignCombatDamage, Some(9));
    let mut expected = action_intent();
    if let UiIntent::TakeAction {
        damage_assignments, ..
    } = &mut expected
    {
        *damage_assignments = vec![crate::intent::CombatDamageInput {
            source: 9,
            recipient: TargetInput::Object(11),
            amount: 2,
        }];
    }
    same_command(
        kernel_with(None, vec![damage]),
        Kind::Damage(action::DamageAction {
            assignments: vec![action::DamageAssignment {
                source: 9,
                target: Some(action::damage_assignment::Target::Card(11)),
                amount: 2,
            }],
        }),
        expected,
    );
}

#[test]
fn refuses_unbound_ambiguous_unknown_and_noncanonical_actions_atomically() {
    let pass = bytes(Kind::Pass(action::EmptyAction {}));
    let mut kernel = kernel_with(
        None,
        vec![offer(mtg::VisibleActionKind::PassPriority, None)],
    );
    rejects(&mut kernel, 1, &pass);
    rejects(&mut kernel, 0, &pass);
    rejects(&mut kernel, 2, &[]);
    rejects(&mut kernel, 2, &[0x12, 0xff]);
    let mut foreign = action::SimulationAction::decode(pass.as_slice()).unwrap();
    foreign.player = 2;
    rejects(&mut kernel, 2, &foreign.encode_to_vec());
    rejects(&mut kernel, 2, &bytes(Kind::Cast(9)));
    let mut unknown = pass.clone();
    unknown.extend_from_slice(&[0xa0, 0x06, 1]);
    rejects(&mut kernel, 2, &unknown);
    let mut duplicate = pass.clone();
    duplicate.extend_from_slice(&[8, 1]);
    rejects(&mut kernel, 2, &duplicate);
    rejects(&mut kernel, 2, &vec![0; 64 * 1024 + 1]);
    let mut duplicate_offer = offer(mtg::VisibleActionKind::PassPriority, None);
    duplicate_offer.offer_id = Some(mtg::ActionOfferId { value: 4_000_002 });
    let mut kernel = kernel_with(
        None,
        vec![
            offer(mtg::VisibleActionKind::PassPriority, None),
            duplicate_offer,
        ],
    );
    rejects(&mut kernel, 2, &pass);
    let mut legacy = connected_kernel();
    rejects(&mut legacy, 2, &pass);
}

#[test]
fn scope_expires_on_new_delivery_gap_disconnect_and_reload() {
    let pass = bytes(Kind::Pass(action::EmptyAction {}));
    let mut kernel = kernel_with(
        None,
        vec![offer(mtg::VisibleActionKind::PassPriority, None)],
    );
    kernel.ingest_server_frame(&frame(3, &view())).unwrap();
    rejects(&mut kernel, 2, &pass);
    kernel.apply_recipient_action(3, &pass).unwrap();
    kernel.ingest_server_frame(&frame(5, &view())).unwrap();
    rejects(&mut kernel, 3, &pass);
    let mut kernel = kernel_with(
        None,
        vec![offer(mtg::VisibleActionKind::PassPriority, None)],
    );
    let saved = kernel.checkpoint_json().unwrap();
    let mut restored = ClientKernel::restore(&MATCH_ID, &CONNECTION_ID, &saved).unwrap();
    rejects(&mut restored, 2, &pass);
    let _ = kernel.transport_closed();
    rejects(&mut kernel, 2, &pass);
}

#[test]
fn whole_pay_preserves_source_order_and_exact_floating_sacrifice_effect_offers() {
    let mut payment = payment_request(71);
    let Some(Request::ManaPayment(r)) = &mut payment.request else {
        panic!()
    };
    r.sources = vec![mtg::ManaSourceOffer {
        offer_id: Some(mtg::ManaSourceOfferId { value: 16 }),
        source: Some(core::ViewHandle { value: 9 }),
        ability_ordinal: 2,
        mana_kind: Some(mtg::ManaKind::Green as i32),
        ability: "Mana ability".into(),
        output: "{G}".into(),
        ..mtg::ManaSourceOffer::default()
    }];
    let mut second = r.sources[0].clone();
    second.source = Some(core::ViewHandle { value: 11 });
    second.offer_id = Some(mtg::ManaSourceOfferId { value: 18 });
    let mut effect = second.clone();
    effect.source = None;
    effect.cost = "Pay 1 life".into();
    effect.effect_handle = Some(7);
    effect.offer_id = Some(mtg::ManaSourceOfferId { value: 19 });
    r.sources.extend([second, effect]);
    r.floating = vec![mtg::FloatingManaOffer {
        offer_id: Some(mtg::ManaSourceOfferId { value: 20 }),
        unit: 3,
        mana_kind: mtg::ManaKind::Green as i32,
        ..mtg::FloatingManaOffer::default()
    }];
    let mut second_mana = r.floating[0].clone();
    second_mana.offer_id = Some(mtg::ManaSourceOfferId { value: 22 });
    r.floating.push(second_mana);
    r.sacrifices = vec![mtg::SacrificeOffer {
        offer_id: Some(mtg::ManaSourceOfferId { value: 21 }),
        object: Some(core::ViewHandle { value: 17 }),
        label: "Sacrifice".into(),
        counter: None,
    }];
    let sources = [1, 0]
        .map(|index| action::ManaAction {
            source: r.sources[index].source.as_ref().unwrap().value,
            ordinal: r.sources[index].ability_ordinal,
            mana: r.sources[index].mana_kind,
            mana_combination: r.sources[index].mana_combination,
            triggered_mana: None,
            sacrifice: None,
            counters_removed: None,
        })
        .to_vec();
    let first_id = r.sources[0].offer_id.as_ref().unwrap().value;
    let request = payment.request;
    let selection = action::PaymentAction {
        counters: Vec::new(),
        floating_assignments: Vec::new(),
        assist_player: None,
        assist_amount: None,
        phyrexian_life: 0,
        sources,
        floating: vec![3, 3],
        sacrifices: vec![17],
        special_sources: vec![7, 7],
    };
    same_command(
        kernel_with(request.clone(), vec![]),
        Kind::Pay(action::PaymentAction {
            floating_assignments: vec![action::FloatingManaAssignment {
                pick: 1,
                requirement: 2,
            }],
            ..selection.clone()
        }),
        UiIntent::ChoosePayment {
            floating_assignments: vec![crate::FloatingManaInput {
                floating: 22,
                requirement: 2,
            }],
            assist_player: None,
            assist_amount: None,
            phyrexian_life: 0,
            decision_id: 71,
            decision_revision: 4,
            choice: 6,
            payment_offer_ids: vec![18, first_id, 19, 19, 20, 22, 21],
            counter_payments: Vec::new(),
            prospective_sources: Vec::new(),
        },
    );
    let mut assistance = request.clone();
    let Some(Request::ManaPayment(assistance_domain)) = assistance.as_mut() else {
        panic!("payment");
    };
    assistance_domain.assist_players = vec![core::PlayerId { value: 2 }];
    same_command(
        kernel_with(assistance.clone(), vec![]),
        Kind::Pay(action::PaymentAction {
            assist_player: Some(2),
            ..action::PaymentAction::default()
        }),
        UiIntent::ChoosePayment {
            floating_assignments: Vec::new(),
            assist_player: Some(2),
            assist_amount: None,
            phyrexian_life: 0,
            decision_id: 71,
            decision_revision: 4,
            choice: mtg::PaymentChoiceKind::Assist as i32,
            payment_offer_ids: vec![],
            counter_payments: Vec::new(),
            prospective_sources: Vec::new(),
        },
    );
    let Some(Request::ManaPayment(assistance_domain)) = assistance.as_mut() else {
        panic!("payment");
    };
    assistance_domain.assist_players.clear();
    assistance_domain.assist_maximum = Some(2);
    same_command(
        kernel_with(assistance.clone(), vec![]),
        Kind::Pay(action::PaymentAction {
            assist_amount: Some(0),
            ..action::PaymentAction::default()
        }),
        UiIntent::ChoosePayment {
            floating_assignments: Vec::new(),
            assist_player: None,
            assist_amount: Some(0),
            phyrexian_life: 0,
            decision_id: 71,
            decision_revision: 4,
            choice: mtg::PaymentChoiceKind::Contribute as i32,
            payment_offer_ids: vec![],
            counter_payments: Vec::new(),
            prospective_sources: Vec::new(),
        },
    );
    for amount in [-1, 3] {
        rejects(
            &mut kernel_with(assistance.clone(), vec![]),
            2,
            &bytes(Kind::Pay(action::PaymentAction {
                assist_amount: Some(amount),
                ..action::PaymentAction::default()
            })),
        );
    }
    let mut kernel = kernel_with(request, vec![]);
    for mutation in 0..5 {
        let mut bad = selection.clone();
        match mutation {
            0 => bad.sources[0].source = 99,
            1 => bad.sources[0].ordinal += 1,
            2 => bad.floating = vec![99],
            3 => bad.sacrifices = vec![17, 17],
            _ => bad.special_sources = vec![99],
        }
        rejects(&mut kernel, 2, &bytes(Kind::Pay(bad)));
    }
    for kind in [
        Kind::PaySource(action::ManaAction::default()),
        Kind::SpendFloating(3),
        Kind::SacrificeForPayment(17),
        Kind::PaySpecial(7),
        Kind::CommitPayment(action::EmptyAction {}),
    ] {
        rejects(&mut kernel, 2, &bytes(kind));
    }
}

#[test]
fn whole_pay_binds_multi_mana_quantity_and_rejects_reused_offers() {
    let mut payment = payment_request(71);
    let Some(Request::ManaPayment(request)) = &mut payment.request else {
        panic!()
    };
    request.floating = [(20, 0), (21, 0), (22, 1), (23, 0)]
        .map(|(id, unit)| mtg::FloatingManaOffer {
            offer_id: Some(mtg::ManaSourceOfferId { value: id }),
            unit,
            mana_kind: mtg::ManaKind::Black as i32,
            ..mtg::FloatingManaOffer::default()
        })
        .to_vec();
    let request = payment.request;
    for (floating, payment_offer_ids) in [
        (vec![0], vec![20]),
        (vec![0, 0], vec![20, 21]),
        (vec![0, 0, 0], vec![20, 21, 23]),
        (vec![0, 1, 0, 0], vec![20, 22, 21, 23]),
    ] {
        same_command(
            kernel_with(request.clone(), vec![]),
            Kind::Pay(action::PaymentAction {
                floating,
                ..action::PaymentAction::default()
            }),
            UiIntent::ChoosePayment {
                floating_assignments: Vec::new(),
                assist_player: None,
                assist_amount: None,
                phyrexian_life: 0,
                decision_id: 71,
                decision_revision: 4,
                choice: 6,
                payment_offer_ids,
                counter_payments: Vec::new(),
                prospective_sources: Vec::new(),
            },
        );
    }
    let mut kernel = kernel_with(request.clone(), vec![]);
    for floating in [vec![0, 0, 0, 0], vec![1, 1], vec![2]] {
        rejects(
            &mut kernel,
            2,
            &bytes(Kind::Pay(action::PaymentAction {
                floating,
                ..action::PaymentAction::default()
            })),
        );
    }
    let pay = bytes(Kind::Pay(action::PaymentAction {
        floating: vec![0, 0, 0],
        ..action::PaymentAction::default()
    }));
    rejects(&mut kernel, 1, &pay); // The prior delivery cannot spend this prompt.
    rejects(&mut kernel, 3, &pay);
    for bad_id in [0, 20] {
        let Some(Request::ManaPayment(mut duplicate)) = request.clone() else {
            panic!()
        };
        duplicate.floating[1].offer_id = Some(mtg::ManaSourceOfferId { value: bad_id });
        // Duplicate/zero published identities are rejected before binding.
        assert!(try_kernel_with(Some(Request::ManaPayment(duplicate)), vec![]).is_err());
    }
}

#[test]
fn optional_kicker_uses_the_typed_offer_and_current_prompt() {
    let kick = bytes(Kind::Kick(action::EmptyAction {}));
    let mut payment = payment_request(71);
    let mut unavailable = kernel_with(payment.request.clone(), vec![]);
    rejects(&mut unavailable, 2, &kick);
    let Some(Request::ManaPayment(request)) = &mut payment.request else {
        panic!("payment fixture")
    };
    request.kicker_available = true;
    let expected = UiIntent::ChoosePayment {
        floating_assignments: Vec::new(),
        assist_player: None,
        assist_amount: None,
        phyrexian_life: 0,
        decision_id: 71,
        decision_revision: 4,
        choice: mtg::PaymentChoiceKind::Kick as i32,
        payment_offer_ids: Vec::new(),
        counter_payments: Vec::new(),
        prospective_sources: Vec::new(),
    };
    same_command(
        kernel_with(payment.request, vec![]),
        Kind::Kick(action::EmptyAction {}),
        expected,
    );
}
