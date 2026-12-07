//! Ordered characteristic operands with game-owned keys.
//!
//! A key vocabulary fixes the slots at the type level. This preserves operand
//! order without admitting duplicate, missing or reordered keys accidentally.
//! Values remain expressions; this module neither evaluates nor normalizes them.
use std::{fmt::Debug, marker::PhantomData};

pub trait CharacteristicKeys<const N: usize>: Debug + Clone + PartialEq + Eq {
    type Key: Copy + Debug + PartialEq + Eq;
    const KEYS: [Self::Key; N];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacteristicValues<K: CharacteristicKeys<N>, V, const N: usize> {
    pub values: [V; N],
    pub keys: PhantomData<K>,
}

impl<K: CharacteristicKeys<N>, V, const N: usize> CharacteristicValues<K, V, N> {
    pub const fn new(values: [V; N]) -> Self {
        Self {
            values,
            keys: PhantomData,
        }
    }

    pub fn entries(&self) -> impl Iterator<Item = (K::Key, &V)> {
        K::KEYS.into_iter().zip(self.values.iter())
    }
}
