//! How fast everyday gameplay is in Juke, next to C that was written by hand. Run it with
//! `cargo bench --bench gameplay`, on a quiet computer. It takes about a minute.
mod race;

fn main() {
    race::everything(&|_| None)
}
