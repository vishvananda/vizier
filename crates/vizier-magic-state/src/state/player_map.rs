//! Sorted inline-first copy-on-write map from [`PlayerId`] to [`PlayerState`].
//!
//! Stores up to two seats inline with per-player [`Shared`] handles so
//! single-player mutations (life, mana, turn usage) never heap-allocate B-tree
//! nodes or clone unaffected players' state.

use std::collections::BTreeMap;
use std::ops::Index;

use smallvec::SmallVec;
use vizier_core::{PlayerId, Shared};

use super::PlayerState;

#[derive(Debug, Default, Eq)]
pub struct PlayerMap {
    entries: SmallVec<[(PlayerId, Shared<PlayerState>); 2]>,
}

impl Clone for PlayerMap {
    #[inline]
    fn clone(&self) -> Self {
        match self.entries.as_slice() {
            [] => Self {
                entries: SmallVec::new(),
            },
            [(k0, v0)] => {
                let mut entries = SmallVec::new();
                entries.push((*k0, v0.clone()));
                Self { entries }
            }
            [(k0, v0), (k1, v1)] => {
                let mut entries = SmallVec::new();
                entries.push((*k0, v0.clone()));
                entries.push((*k1, v1.clone()));
                Self { entries }
            }
            slice => Self {
                entries: SmallVec::from_vec(slice.to_vec()),
            },
        }
    }
}

impl PartialEq for PlayerMap {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.entries.len() == other.entries.len()
            && self
                .entries
                .iter()
                .zip(other.entries.iter())
                .all(|((lk, lv), (rk, rv))| lk == rk && lv == rv)
    }
}

impl PlayerMap {
    #[must_use]
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[inline]
    fn position(&self, player: PlayerId) -> Result<usize, usize> {
        let slice = self.entries.as_slice();
        if slice.len() <= 4 {
            for (index, (key, _)) in slice.iter().enumerate() {
                match key.cmp(&player) {
                    std::cmp::Ordering::Equal => return Ok(index),
                    std::cmp::Ordering::Greater => return Err(index),
                    std::cmp::Ordering::Less => {}
                }
            }
            Err(slice.len())
        } else {
            slice.binary_search_by_key(&player, |(key, _)| *key)
        }
    }

    #[must_use]
    #[inline]
    pub fn get(&self, player: &PlayerId) -> Option<&PlayerState> {
        let slice = self.entries.as_slice();
        if slice.len() == 2 {
            if slice[0].0 == *player {
                return Some(&slice[0].1);
            }
            if slice[1].0 == *player {
                return Some(&slice[1].1);
            }
            return None;
        }
        let index = self.position(*player).ok()?;
        Some(&slice[index].1)
    }

    #[inline]
    pub fn get_mut(&mut self, player: &PlayerId) -> Option<&mut PlayerState> {
        let index = self.position(*player).ok()?;
        Some(self.entries[index].1.make_mut())
    }

    #[must_use]
    #[inline]
    pub fn contains_key(&self, player: &PlayerId) -> bool {
        self.position(*player).is_ok()
    }

    #[inline]
    pub fn insert(&mut self, key: PlayerId, value: PlayerState) -> Option<PlayerState> {
        match self.position(key) {
            Ok(index) => {
                let prev = std::mem::replace(&mut self.entries[index].1, Shared::new(value));
                Some(prev.into_inner())
            }
            Err(index) => {
                self.entries.insert(index, (key, Shared::new(value)));
                None
            }
        }
    }

    #[inline]
    pub fn remove(&mut self, key: &PlayerId) -> Option<PlayerState> {
        let index = self.position(*key).ok()?;
        let (_, value) = self.entries.remove(index);
        Some(value.into_inner())
    }

    #[inline]
    pub fn iter(&self) -> PlayerMapIter<'_> {
        PlayerMapIter(self.entries.iter())
    }

    #[inline]
    pub fn iter_mut(&mut self) -> PlayerMapIterMut<'_> {
        PlayerMapIterMut(self.entries.iter_mut())
    }

    #[inline]
    pub fn keys(&self) -> impl ExactSizeIterator<Item = &PlayerId> + DoubleEndedIterator {
        self.entries.iter().map(|(key, _)| key)
    }

    #[inline]
    pub fn values(&self) -> impl ExactSizeIterator<Item = &PlayerState> + DoubleEndedIterator {
        self.entries.iter().map(|(_, value)| &**value)
    }

    #[inline]
    pub fn values_mut(
        &mut self,
    ) -> impl ExactSizeIterator<Item = &mut PlayerState> + DoubleEndedIterator {
        self.entries.iter_mut().map(|(_, value)| value.make_mut())
    }
}

pub struct PlayerMapIter<'a>(std::slice::Iter<'a, (PlayerId, Shared<PlayerState>)>);

impl<'a> Iterator for PlayerMapIter<'a> {
    type Item = (&'a PlayerId, &'a PlayerState);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(|(key, value)| (key, &**value))
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl DoubleEndedIterator for PlayerMapIter<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.next_back().map(|(key, value)| (key, &**value))
    }
}

impl ExactSizeIterator for PlayerMapIter<'_> {}

pub struct PlayerMapIterMut<'a>(std::slice::IterMut<'a, (PlayerId, Shared<PlayerState>)>);

impl<'a> Iterator for PlayerMapIterMut<'a> {
    type Item = (&'a PlayerId, &'a mut PlayerState);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(|(key, value)| (&*key, value.make_mut()))
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl DoubleEndedIterator for PlayerMapIterMut<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0
            .next_back()
            .map(|(key, value)| (&*key, value.make_mut()))
    }
}

impl ExactSizeIterator for PlayerMapIterMut<'_> {}

impl Index<&PlayerId> for PlayerMap {
    type Output = PlayerState;

    #[inline]
    fn index(&self, index: &PlayerId) -> &Self::Output {
        self.get(index).expect("player exists in PlayerMap")
    }
}

impl<'a> IntoIterator for &'a PlayerMap {
    type Item = (&'a PlayerId, &'a PlayerState);
    type IntoIter = PlayerMapIter<'a>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a> IntoIterator for &'a mut PlayerMap {
    type Item = (&'a PlayerId, &'a mut PlayerState);
    type IntoIter = PlayerMapIterMut<'a>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

impl From<BTreeMap<PlayerId, PlayerState>> for PlayerMap {
    #[inline]
    fn from(map: BTreeMap<PlayerId, PlayerState>) -> Self {
        let mut entries = SmallVec::with_capacity(map.len());
        for (key, value) in map {
            entries.push((key, Shared::new(value)));
        }
        Self { entries }
    }
}

impl FromIterator<(PlayerId, PlayerState)> for PlayerMap {
    #[inline]
    fn from_iter<I: IntoIterator<Item = (PlayerId, PlayerState)>>(iter: I) -> Self {
        let mut map = Self::new();
        for (key, value) in iter {
            map.insert(key, value);
        }
        map
    }
}
