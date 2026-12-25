//! Changing the `<key>` entries of a settings file, for its settings app. A key
//! chosen for an action is taken from the one that had it, so what is written
//! never gives a key twice; an action back to its own keys has no entry.

use super::{KeyEntry, KeyTable, Keys};

/// One change of the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyEdit<A> {
    /// A key of an action in the place of another, or (`None`) one more.
    Set(A, Option<Keys>, Keys),
    Remove(A, Keys),
    /// Back to the action's own keys.
    Reset(A),
}

/// The `<key>` entries an application's settings hold.
pub trait KeyList<A: Copy + PartialEq> {
    fn entries(&self) -> &[KeyEntry<A>];
    fn replace_keys(&mut self, at: usize, keys: Vec<Keys>);
    fn remove_entry(&mut self, at: usize);
    fn add_entry(&mut self, entry: KeyEntry<A>);
    /// The keys in use: the application's own, with the entries over them.
    fn table(&self) -> KeyTable<A>;
    /// The keys `action` has with no entry.
    fn defaults_of(&self, action: A) -> Vec<Keys>;

    /// Whether the application takes `keys` as a shortcut.
    fn accepts(&self, _keys: Keys) -> bool {
        true
    }

    /// Makes `edit`; one that changes nothing leaves the entries alone.
    fn apply(&mut self, edit: KeyEdit<A>) {
        let action = match edit {
            KeyEdit::Set(action, ..) | KeyEdit::Remove(action, _) | KeyEdit::Reset(action) => {
                action
            }
        };
        let had: Vec<Keys> = self.table().keys_of(action).collect();
        let mut keys = had.clone();
        match edit {
            KeyEdit::Set(_, _, new) if keys.contains(&new) || !self.accepts(new) => return,
            KeyEdit::Set(_, old, new) => {
                match old.and_then(|old| keys.iter().position(|&key| key == old)) {
                    Some(at) => keys[at] = new,
                    None => keys.push(new),
                }
            }
            KeyEdit::Remove(_, old) => keys.retain(|&key| key != old),
            KeyEdit::Reset(_) => keys = self.defaults_of(action),
        }
        if keys != had {
            give(self, action, keys);
        }
    }
}

/// Gives `action` the keys `keys`, and takes them from any other entry.
fn give<A: Copy + PartialEq, L: KeyList<A> + ?Sized>(list: &mut L, action: A, keys: Vec<Keys>) {
    for at in (0..list.entries().len()).rev() {
        let entry = &list.entries()[at];
        if entry.action == action || !entry.keys.iter().any(|key| keys.contains(key)) {
            continue;
        }
        let other = entry.action;
        let mut left = entry.keys.clone();
        left.retain(|key| !keys.contains(key));
        if left == list.defaults_of(other) {
            list.remove_entry(at);
        } else {
            list.replace_keys(at, left);
        }
    }
    let own = list.entries().iter().position(|e| e.action == action);
    // Its own keys again need no entry.
    if keys == list.defaults_of(action) {
        if let Some(at) = own {
            list.remove_entry(at);
        }
        return;
    }
    match own {
        Some(at) => list.replace_keys(at, keys),
        None => list.add_entry(KeyEntry { action, keys }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Keys = Keys::plain(b'S' as u16);
    const R: Keys = Keys::plain(b'R' as u16);
    const M: Keys = Keys::plain(b'M' as u16);

    /// Two actions, `'s'` on S and `'r'` on R.
    #[derive(Default)]
    struct List(Vec<KeyEntry<char>>);

    impl KeyList<char> for List {
        fn entries(&self) -> &[KeyEntry<char>] {
            &self.0
        }
        fn replace_keys(&mut self, at: usize, keys: Vec<Keys>) {
            self.0[at].keys = keys;
        }
        fn remove_entry(&mut self, at: usize) {
            self.0.remove(at);
        }
        fn add_entry(&mut self, entry: KeyEntry<char>) {
            self.0.push(entry);
        }
        fn table(&self) -> KeyTable<char> {
            KeyTable::new(&[(S, 's'), (R, 'r')], &self.0).0
        }
        fn defaults_of(&self, action: char) -> Vec<Keys> {
            vec![if action == 's' { S } else { R }]
        }
    }

    fn keys_of(list: &List, action: char) -> Vec<Keys> {
        list.table().keys_of(action).collect()
    }

    #[test]
    fn a_key_given_is_taken_from_the_one_that_had_it() {
        let mut list = List::default();
        list.apply(KeyEdit::Set('r', None, S));
        assert_eq!(list.table().find(S), Some('r'));
        assert!(keys_of(&list, 's').is_empty());
        // Moved again: `s` has its own back.
        list.apply(KeyEdit::Set('r', Some(S), M));
        assert_eq!(list.table().find(S), Some('s'));
    }

    #[test]
    fn an_action_back_to_its_own_keys_leaves_no_entry() {
        let mut list = List::default();
        list.apply(KeyEdit::Set('s', None, M));
        list.apply(KeyEdit::Reset('s'));
        assert!(list.0.is_empty());
        list.apply(KeyEdit::Remove('s', S));
        assert!(keys_of(&list, 's').is_empty());
        list.apply(KeyEdit::Set('s', None, S));
        assert!(list.0.is_empty());
    }

    #[test]
    fn a_reset_takes_the_default_back() {
        let mut list = List::default();
        list.apply(KeyEdit::Set('r', None, S));
        list.apply(KeyEdit::Reset('s'));
        assert_eq!(list.table().find(S), Some('s'));
        // The entry of `r` is down to its own key, so it is gone.
        assert!(list.0.is_empty());
    }
}
