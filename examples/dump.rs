// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl

//! Calls every reader method once and prints the result and how long it took.
//!
//! ```sh
//! cargo run --release --example dump             # stable or lazer, whichever runs
//! cargo run --release --example dump -- --lazer  # only lazer (or --stable)
//! ```

use std::fmt::Debug;
use std::time::Instant;

use osu_memory_reader::{BassDensity, Clients, OsuReader, unstable_rate};

fn show<T: Debug>(name: &str, read: impl FnOnce() -> osu_memory_reader::Result<T>) -> Option<T> {
    let start = Instant::now();
    let result = read();
    let elapsed = start.elapsed();
    match &result {
        Ok(value) => println!("{name} ({elapsed:.1?}): {value:#?}"),
        Err(e) => println!("{name} ({elapsed:.1?}): error: {e}"),
    }
    result.ok()
}

/// `--stable` and `--lazer` pick the clients; neither means both.
fn clients_from_args() -> Clients {
    let mut clients = Clients::NONE;
    for arg in std::env::args() {
        match arg.as_str() {
            "--stable" => clients |= Clients::STABLE,
            "--lazer" => clients |= Clients::LAZER,
            _ => {}
        }
    }
    if clients.is_empty() { Clients::ALL } else { clients }
}

fn main() {
    let start = Instant::now();
    let reader = match OsuReader::attach(clients_from_args()) {
        Ok(reader) => reader,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    println!("attached to osu! {} (pid {}) in {:.1?}\n", reader.client(), reader.pid(), start.elapsed());

    #[cfg(feature = "lazer")]
    if let Some(lazer) = reader.as_lazer() {
        println!("lazer {} with offsets for {}\n", lazer.version().unwrap_or("?"), lazer.offsets().version());
    }

    show("status", || reader.status());
    show("play_time", || reader.play_time());
    if let Some(mods) = show("menu_mods", || reader.menu_mods()) {
        println!("  -> {}", if mods.is_empty() { "NM".to_string() } else { mods.to_string() });
    }
    show("chat_status", || reader.chat_status());
    show("is_interface_visible", || reader.is_interface_visible());
    show("is_watching_replay", || reader.is_watching_replay());
    show("is_replay_ui_hidden", || reader.is_replay_ui_hidden());
    show("songs_folder", || reader.songs_folder());
    show("beatmap", || reader.beatmap());
    show("audio_length", || reader.audio_length());
    if let Some(Some(spectrum)) = show("audio_spectrum", || reader.audio_spectrum()) {
        println!("  -> bass density {:.2}", BassDensity::new().update(&spectrum));
    }
    show("user", || reader.user());

    if let Some(Some(play)) = show("gameplay", || reader.gameplay()) {
        if let Some(mode) = play.mode {
            println!(
                "  -> accuracy {:.2}%  grade {}",
                play.hits.accuracy(mode, play.mods),
                play.hits.grade(mode, play.mods)
            );
        }
        if let Ok(Some(errors)) = reader.hit_errors(0) {
            println!("  -> unstable rate {:.2}", unstable_rate(&errors, play.mods));
        }
    }
    show("key_overlay", || reader.key_overlay());
    show("hit_errors", || reader.hit_errors(0).map(|e| e.map(|e| e.len())));
    show("leaderboard", || reader.leaderboard());
    show("result_screen", || reader.result_screen());
    show("settings", || reader.settings());
    show("mania_scroll_speed", || reader.mania_scroll_speed());

    #[cfg(feature = "stable")]
    if let Some(stable) = reader.as_stable() {
        show("game_time", || stable.game_time());
        show("skin_folder", || stable.skin_folder());
        show("tourney", || stable.tourney());
        show("tourney_chat", || stable.tourney_chat());
        show("spectating_user", || stable.spectating_user());
    }
}
