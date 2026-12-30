use super::{CanonicalHasher, NumberExpr, NumberVariable};
pub fn hash_number(hash: &mut CanonicalHasher, value: Option<&NumberExpr>) {
    let Some(value) = value else {
        hash.tag(0);
        return;
    };
    match value {
        NumberExpr::Extension(crate::NumberQuery::SelectedManaSymbols { color, per_symbol }) => {
            hash.tag(13);
            hash.tag(color.runtime_bit());
            hash.i64(*per_symbol);
        }
        NumberExpr::Extension(crate::NumberQuery::AdditionalCostObjectPower) => hash.tag(16),
        NumberExpr::Extension(crate::NumberQuery::GrantingObjectCounterCount(counter)) => {
            hash.tag(17);
            hash.i64(counter.runtime_tag());
        }
        NumberExpr::Extension(crate::NumberQuery::SourceCounterCount(counter)) => {
            hash.tag(18);
            hash.i64(counter.runtime_tag());
        }
        NumberExpr::Constant(value) => {
            hash.tag(1);
            hash.i64(*value);
        }
        NumberExpr::Variable(value) => {
            hash.tag(2);
            hash.tag(match value {
                NumberVariable::Star => 1,
                NumberVariable::ChosenX => 2,
                NumberVariable::TargetManaValue => 3,
                NumberVariable::ControllerSpeed => 4,
            });
        }
        NumberExpr::Extension(crate::NumberQuery::ControllerOpponentsAttackedThisCombat) => {
            hash.tag(11);
        }
        NumberExpr::Extension(crate::NumberQuery::ControllerNonhandSpellsCastThisTurn) => {
            hash.tag(14);
        }
        NumberExpr::Extension(crate::NumberQuery::ControllerAttackingCreatureCount) => hash.tag(7),
        NumberExpr::Extension(crate::NumberQuery::ControlledCreaturesWithCounterCount(counter)) => {
            hash.tag(5);
            hash.i64(counter.runtime_tag());
        }
        NumberExpr::Extension(crate::NumberQuery::ControlledPermanentColorCount) => {
            hash.tag(9);
        }
        NumberExpr::Extension(crate::NumberQuery::TimesKicked(multiplier)) => {
            hash.tag(6);
            hash.u32(u32::from(*multiplier));
        }
        NumberExpr::Extension(crate::NumberQuery::ControlledColoredCreaturesCount(color)) => {
            hash.tag(8);
            hash.tag(color.runtime_bit());
        }
        NumberExpr::Extension(crate::NumberQuery::GraveyardCardTypeCount(kind)) => {
            hash.tag(10);
            hash.tag(kind.runtime_bit());
        }
        NumberExpr::Extension(crate::NumberQuery::ControlledBasicLandTypeCount) => hash.tag(12),
        NumberExpr::Extension(crate::NumberQuery::ControlledCreatureCount) => hash.tag(15),
        NumberExpr::Extension(crate::NumberQuery::ControllerHandCardCount) => hash.tag(28),
        NumberExpr::Extension(crate::NumberQuery::ControllerCommanderColorCount) => hash.tag(29),
        NumberExpr::Add(left, right) => {
            hash.tag(3);
            hash_number(hash, Some(left));
            hash_number(hash, Some(right));
        }
        NumberExpr::Subtract(left, right) => {
            hash.tag(4);
            hash_number(hash, Some(left));
            hash_number(hash, Some(right));
        }
    }
}
