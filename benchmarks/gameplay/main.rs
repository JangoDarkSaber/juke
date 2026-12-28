//! How fast everyday gameplay is in Juke, next to C that was written by hand. Run it with
//! `cargo bench --bench gameplay`, on a quiet computer. It takes about two minutes. `-- edits` measures only the live
//! edits, and how long it takes to open a world.
mod race;

fn main() {
    if std::env::args().any(|a| a == "edits") {
        race::opening();
        race::edits()
    } else {
        race::everything(&|_| None)
    }
}
