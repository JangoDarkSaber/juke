//! Time per tick for every version, with nothing drawn. Run with: cargo bench-both
use bevy::prelude::*;
use lab::{Player, testing::Game};
use std::time::Instant;

/// Average, 99th percentile, 99.9th percentile and worst, in microseconds.
fn measure(mut g: Game, players: usize, ticks: usize) -> [f64; 4] {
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
    let mut times: Vec<f64> = (0..ticks)
        .map(|_| {
            let t = Instant::now();
            frame(&mut g);
            t.elapsed().as_secs_f64() * 1e6
        })
        .collect();
    times.sort_by(f64::total_cmp);
    [times.iter().sum::<f64>() / ticks as f64, times[ticks * 99 / 100], times[ticks * 999 / 1000], times[ticks - 1]]
}
fn versions() -> [(&'static str, Game); 4] {
    [
        ("Bevy alone", Game::new(60, "", |_| |_: &mut App| {})),
        ("Rust", Game::new(60, rust_jump_lab::BUILT_IN, |path| rust_jump_lab::RustPlugin { path })),
        ("Volley", Game::new(60, volley_jump_lab::BUILT_IN, |path| volley_jump_lab::VolleyPlugin { path })),
        ("Lua", Game::new(60, lua_jump_lab::BUILT_IN, |path| lua_jump_lab::LuaPlugin { path })),
    ]
}

fn main() {
    println!("Microseconds per tick, average and 99th percentile, including Bevy's own work");
    println!("{:>8} {:>20} {:>20} {:>20} {:>20}", "players", "Bevy alone", "Rust", "Volley", "Lua");
    for players in [2, 100, 1000, 10000] {
        let cells = versions().map(|(_, game)| {
            let [average, p99, ..] = measure(game, players, 1200);
            format!("{:>20}", format!("{average:.0} / {p99:.0}"))
        });
        println!("{players:>8} {}", cells.join(" "));
    }
    println!("\nFive minutes with 300 players: average, slowest 1 in 1,000, and slowest of all");
    for (name, game) in versions() {
        let [average, _, p999, worst] = measure(game, 300, 18_000);
        println!("{name:>12} {average:>8.0} {p999:>8.0} {worst:>8.0}");
    }
}
