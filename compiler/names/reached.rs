//! Whom a game reaches. A library can have more in it than a game needs. What a game does not reach is checked like everything
//! else, and that is all: it is not in the number of the program, and nothing that is in there depends on it. So a library can
//! get new parts, and no game notices.
//!
//! **A game reaches whoever could matter to it.** That is everything in its own files, every object, because a host can make one
//! at any time, and every part that one of these names anywhere. Whoever is reached counts as a whole. Which of the functions in
//! there are ever called makes no difference.
use super::{Found, Scopes, named_in, of};
use crate::names::Read;
use crate::syntax::Thing;

/// Whether the game reaches each of them. The things in the tree stay as they are.
pub(super) fn reached(read: &[Read], home: &[usize], tree: &mut [Thing], scopes: &Scopes) -> Vec<bool> {
    let is_own = |f: usize| of(read[f].file) == of(read[0].file);
    let mut all: Vec<bool> = tree.iter().zip(home).map(|(t, f)| !t.is_part || is_own(*f)).collect();
    if all.iter().all(|r| *r) {
        return all;
    }
    let mut next: Vec<usize> = (0..tree.len()).filter(|i| all[*i]).collect();
    while let Some(i) = next.pop() {
        // `Coin()` can be a call. If it is a new part, somebody here keeps a list of them, and that is a name as well
        named_in(&mut tree[i], &mut |name, can_be_a_call| {
            if let Some(Found::One(who)) = scopes.knows[home[i]].get(name).filter(|_| !can_be_a_call)
                && !std::mem::replace(&mut all[*who], true)
            {
                next.push(*who)
            }
        })
    }
    all
}
