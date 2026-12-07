use vizier_content_magic::{PermanentSetColor, PermanentSetController};
use vizier_core::PlayerId;

use super::{CardPack, CharacteristicQuery, FOREST, SOURCES, build_state};
use crate::state::{CharacteristicError, ObjectRole, derive_characteristics};

pub(super) fn verify_contract(pack: &CardPack) {
    let (mut state, objects, rules) = build_state(pack, true, 8).expect("cache fixture");
    let sources = &objects[objects.len() - SOURCES - 1..objects.len() - 1];
    let ObjectRole::Permanent(first) = &mut state.objects_mut().get_mut(sources[0]).unwrap().role
    else {
        panic!("fixture permanent");
    };
    first.base_controller = PlayerId(2);
    let modifier = pack.id_for_oracle(super::MODIFIER).unwrap();
    let ability = pack.default_face(modifier).unwrap().abilities[0];
    let condition = pack
        .catalog()
        .ability(ability)
        .unwrap()
        .static_contributions[0]
        .condition
        .as_ref()
        .unwrap();
    let mut query = CharacteristicQuery::cached(&state, pack.catalog(), &rules, true);
    for (index, source) in sources.iter().enumerate() {
        assert_eq!(query.condition_holds(*source, condition), Ok(index != 0));
        assert_eq!(query.condition_holds(*source, condition), Ok(index != 0));
        let mut negated = condition.clone();
        negated.negated = true;
        assert_eq!(query.condition_holds(*source, &negated), Ok(index == 0));
    }
    let source = sources[1];
    let mut changed = condition.clone();
    changed.predicate.controller = Some(PermanentSetController::SourceChosenPlayer { slot: 0 });
    assert_eq!(query.condition_holds(source, &changed), Ok(false));
    changed = condition.clone();
    changed.predicate.color = Some(PermanentSetColor::SourceChosenColor { slot: 0 });
    assert_eq!(query.condition_holds(source, &changed), Ok(false));
    for object in &objects {
        assert_eq!(
            query.derive(*object),
            derive_characteristics(&state, pack.catalog(), &rules, *object),
        );
    }
    assert_eq!(query.derive(objects[0]).unwrap().power.unwrap().get(), 5);
    query.corrupt_condition_for_test();
    assert_eq!(
        query.condition_holds(sources[0], condition),
        Err(CharacteristicError::ConditionCacheMismatch),
    );
    drop(query);

    // The borrow must end before mutation. A new query owns an empty cache.
    super::super::l200::replace_card(&mut state, pack, *objects.last().unwrap(), FOREST)
        .expect("change the witness");
    let mut query = CharacteristicQuery::cached(&state, pack.catalog(), &rules, true);
    assert_eq!(query.condition_holds(source, condition), Ok(false));
    for object in &objects {
        assert_eq!(
            query.derive(*object),
            derive_characteristics(&state, pack.catalog(), &rules, *object),
        );
    }
    assert_eq!(query.derive(objects[0]).unwrap().power.unwrap().get(), 2);
}
