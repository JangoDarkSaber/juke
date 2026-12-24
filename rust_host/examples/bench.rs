//! Time per tick for both versions, with nothing drawn. Run with: cargo bench-both
use bevy::prelude::*;
use lab::{Player, testing::Game};
use std::time::Instant;

fn measure(mut g: Game, players: usize) -> (f64, f64) {
    for i in 2..players {
        g.app.world_mut().spawn(Player { name: "Extra", own_jump_speed: (i % 2 == 0).then_some(7.5) });
    }
    let mut n = 1u64;
    let mut frame = |g: &mut Game| {
        n = n * 48271 % 2147483647;
        g.press((n % 3) as f32 - 1.0, n % 41 == 0, n % 67 == 0)
    };
    for _ in 0..120 {
        frame(&mut g)
    }
    let mut times: Vec<f64> = (0..1200)
        .map(|_| {
            let t = Instant::now();
            frame(&mut g);
            t.elapsed().as_secs_f64() * 1e6
        })
        .collect();
    times.sort_by(f64::total_cmp);
    (times.iter().sum::<f64>() / times.len() as f64, times[times.len() * 99 / 100])
}

fn main() {
    println!("Microseconds per tick, average and 99th percentile, including Bevy's own work");
    println!("{:>8} {:>20} {:>20} {:>20}", "players", "Bevy alone", "Rust", "Volley");
    for players in [2, 100, 1000, 10000] {
        let bare = measure(Game::new(60, "", |_| |_: &mut App| {}), players);
        let rust = measure(Game::new(60, rust_jump_lab::BUILT_IN, |path| rust_jump_lab::RustPlugin { path }), players);
        let volley =
            measure(Game::new(60, volley_jump_lab::BUILT_IN, |path| volley_jump_lab::VolleyPlugin { path }), players);
        let show = |(a, p): (f64, f64)| format!("{a:.0} / {p:.0}");
        println!("{players:>8} {:>20} {:>20} {:>20}", show(bare), show(rust), show(volley));
    }
}
