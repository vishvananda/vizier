use super::*;
use crate::state::MagicCost as _;

pub(super) fn merge_preserves_identity_and_separates_components() {
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000140","name":"Generic Winged Creature","layout":"normal","type_line":"Creature","oracle_text":"Flying","power":"1","toughness":"1","keywords":["Flying"]}"#
    );
    let pack = CardPack::from_json_lines(&cards).expect("card pack");
    for over in [false, true] {
        let mut state = new_state();
        let battlefield = region(&state, ZoneKind::Battlefield, None);
        let stack = ObjectLocation {
            region: state
                .instances
                .get(state.root_game)
                .unwrap()
                .regions
                .iter()
                .find_map(|(id, region)| (region.kind == ZoneKind::Stack).then_some(id))
                .unwrap(),
            container: None,
        };
        let hand = region(&state, ZoneKind::Hand, Some(PlayerId(1)));
        let source = add_card(&mut state, &pack, PlayerId(1), stack);
        let target = add_card(&mut state, &pack, PlayerId(1), battlefield);
        let (flying, ability) = copy_source(&mut state, &pack, source, target);
        state.objects_mut().get_mut(source).unwrap().role =
            ObjectRole::Spell(vizier_core::Shared::new(super::super::SpellState {
                controller: PlayerId(1),
                cast_from: hand,
                cast_via: super::super::CastMethod::Alternative(RuleTag(702_140)),
                program: vizier_content_magic::ProgramId::from_index(u32::MAX),
                choices: StackChoices::default(),
                cost: super::super::LockedCost::mana(Vec::new()),
                payment: PaymentRecord {
                    payments: Vec::new(),
                },
                cast_event: EventSeq(0),
            }));
        state.objects_mut().get_mut(target).unwrap().role = permanent(PlayerId(1));
        let ObjectRole::Permanent(permanent) =
            &mut state.objects_mut().get_mut(target).unwrap().role
        else {
            panic!("permanent");
        };
        permanent.tapped = true;
        permanent.damage.marked = CheckedI64::new(1);
        let before = state.objects().get(target).unwrap().clone();
        let incoming = state
            .objects()
            .get(source)
            .unwrap()
            .representation
            .card_like()
            .unwrap()
            .clone();
        let source_component = incoming.components()[0];
        let mut token = incoming.clone();
        token.copy = None;
        token.substrate = CardSubstrate::Token {
            definition: vizier_content_magic::TokenDefId::from_index(0),
            owner: PlayerId(1),
            created_by: ObjectReference::Live(target),
            creation_colors: None,
            creation_x: None,
        };
        let mixed = super::super::mutated_components::merge(&incoming, &token, over).unwrap();
        assert_eq!(
            mixed.is_token(),
            !over,
            "token status comes from the top component"
        );
        assert_eq!(mixed.card_definition().is_some(), over);
        assert_eq!(mixed.components(), incoming.components());
        let spell = propose_zone_changes(
            &state,
            &ZoneChangeContext {
                catalog: pack.catalog(),
                characteristic_rules: &CharacteristicRules::default(),
            },
            &[ZoneChangeRequest::retire(source)],
        )
        .unwrap();
        let mut event = zone_event(&state, spell.clone());
        event.kind = MagicEventKind::ObjectsMerged {
            target,
            over,
            spell,
        };
        let original = state.clone();
        let mut invalid = event.clone();
        let MagicEventKind::ObjectsMerged {
            target: invalid_target,
            ..
        } = &mut invalid.kind
        else {
            unreachable!()
        };
        *invalid_target = source;
        assert!(apply_committed_event(&mut state, &invalid).is_err());
        assert_eq!(state, original, "failed mutation is atomic");
        apply_committed_event(&mut state, &event).expect("atomic mutation");
        assert_ne!(state.canonical_hash(), original.canonical_hash());
        assert!(state.objects().get(source).is_none());
        assert_eq!(
            state
                .components
                .get(source_component)
                .unwrap()
                .current_object,
            Some(target)
        );
        let mut after = state.objects().get(target).unwrap().clone();
        let combined = after.representation.card_like().unwrap();
        let CardSubstrate::Components {
            arrangement: ComponentArrangement::Mutated { parts, mutations },
            ..
        } = &combined.substrate
        else {
            panic!("merged components");
        };
        assert_eq!(*mutations, 1);
        assert_eq!(parts.len(), 2);
        assert_eq!(
            parts[usize::from(!over)].components(),
            incoming.components()
        );
        assert_eq!(combined.components().len(), 2);
        after.representation = before.representation.clone();
        assert_eq!(
            after, before,
            "mutation preserves every existing permanent fact"
        );
        state.validate().expect("merged graph");
        let mut copied = derive_copiable_values(
            &state,
            pack.catalog(),
            &CharacteristicRules::default(),
            target,
        )
        .unwrap();
        assert_eq!(
            copied.power,
            Some(CheckedI64::new(if over { 7 } else { 2 }))
        );
        assert!(
            copied.keywords.contains(&flying),
            "abilities of copied components survive below the top"
        );
        copied.power = Some(CheckedI64::new(9));
        assert_eq!(
            copied.abilities,
            vec![ability, ability],
            "copies retain both instances contributed by mutation components"
        );
        copied.keywords.clear();
        let Representation::CardLike(card) =
            &mut state.objects_mut().get_mut(target).unwrap().representation
        else {
            panic!("card");
        };
        card.copy = Some(Box::new(CopyState {
            copiable: copied,
            copied_from: ObjectReference::Live(target),
            creator: None,
            established_at: Timestamp(0),
            beneath: Vec::new(),
            other_face: None,
            other_face_nonmodal: false,
        }));
        let copied = derive_copiable_values(
            &state,
            pack.catalog(),
            &CharacteristicRules::default(),
            target,
        )
        .unwrap();
        assert_eq!(copied.power, Some(CheckedI64::new(9)));
        assert!(
            !copied.keywords.contains(&flying),
            "a copy after mutation replaces the whole merged object's copiable values"
        );
        assert_separated_departure(&mut state, &pack, target);
    }
}

fn copy_source(
    state: &mut MagicState,
    pack: &CardPack,
    source: ObjectId,
    target: ObjectId,
) -> (
    vizier_content_magic::KeywordAbilityId,
    vizier_content_magic::AbilityDefId,
) {
    let mut values = derive_copiable_values(
        state,
        pack.catalog(),
        &CharacteristicRules::default(),
        target,
    )
    .unwrap();
    values.power = Some(CheckedI64::new(7));
    let flying = pack.catalog().registries.keywords.id_for("Flying").unwrap();
    values.keywords.push(flying);
    let warden = pack
        .id_for_oracle("f3fad295-1af2-4ecc-8546-b121ad6be27b")
        .unwrap();
    let ability = pack
        .catalog()
        .face(pack.get(warden).unwrap().default_face)
        .unwrap()
        .abilities[0];
    values.abilities = [ability, ability].into();
    let Representation::CardLike(card) =
        &mut state.objects_mut().get_mut(source).unwrap().representation
    else {
        panic!("card");
    };
    card.copy = Some(Box::new(CopyState {
        copiable: values,
        copied_from: ObjectReference::Live(target),
        creator: None,
        established_at: Timestamp(0),
        beneath: Vec::new(),
        other_face: None,
        other_face_nonmodal: false,
    }));

    (flying, ability)
}

fn assert_separated_departure(state: &mut MagicState, pack: &CardPack, target: ObjectId) {
    let graveyard = region(state, ZoneKind::Graveyard, Some(PlayerId(1)));
    let departing = propose_zone_changes(
        state,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &CharacteristicRules::default(),
        },
        &[ZoneChangeRequest::move_to(
            target,
            state.root_game,
            graveyard,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )],
    )
    .unwrap();
    assert_eq!(departing.transitions[0].successors.len(), 2);
    let ids = departing.transitions[0]
        .successors
        .iter()
        .map(|successor| successor.object.id)
        .collect::<Vec<_>>();
    assert_ne!(ids[0], ids[1]);
    let departure_event = zone_event(state, departing);
    apply_committed_event(state, &departure_event).unwrap();
    for id in ids {
        let card = state
            .objects()
            .get(id)
            .unwrap()
            .representation
            .card_like()
            .unwrap();
        assert_eq!(card.components().len(), 1);
        assert!(matches!(
            &card.substrate,
            CardSubstrate::Components {
                arrangement: ComponentArrangement::Single { .. },
                ..
            }
        ));
        assert!(card.copy.is_none());
    }
    state.validate().expect("separated graph");
}
