//! How deep a program can go. The checker looks into a function while it is still at the call, and into blocks and brackets
//! from the outside in. All of that is on the stack, and one that is too small takes the whole engine down. So there is a
//! limit, and a stack that is large enough for it, whatever thread a host calls from.
use std::panic::resume_unwind;
use std::thread::{Builder, scope};

/// So many blocks and brackets can be inside of each other, with those of all functions on the way.
pub const DEEPEST: u32 = 500;
/// Each of them takes up to 7 KB, or 70 KB if the compiler itself is not optimized. What is never touched costs nothing.
const STACK: usize = 64 << 20;

/// Does this on a stack of its own.
pub(crate) fn with_room<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    scope(|s| {
        let it = Builder::new().stack_size(STACK).spawn_scoped(s, work).expect("a thread for the compiler");
        it.join().unwrap_or_else(|why| resume_unwind(why))
    })
}
