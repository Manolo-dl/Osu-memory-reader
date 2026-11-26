// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl

//! Reads live data from a running **osu! stable** process: the selected
//! beatmap and its files, the game state, the play in progress, results,
//! leaderboard, user profile, settings and tournament client data.
//!
//! This is a Rust port of the stable memory reader in
//! [tosu](https://github.com/tosuapp/tosu), without the server: you get plain
//! Rust values and decide what to do with them.
//!
//! # Example
//!
//! ```no_run
//! use osu_memory_reader::{Clients, GameState, OsuReader};
//!
//! let reader = OsuReader::attach(Clients::ALL)?;
//!
//! if let Some(beatmap) = reader.beatmap()? {
//!     println!("{} - {} [{}]", beatmap.artist, beatmap.title, beatmap.difficulty);
//!
//!     let paths = reader.beatmap_paths(&beatmap)?;
//!     println!(".osu: {}", paths.osu.display());
//! }
//!
//! if reader.status()? == GameState::Play {
//!     if let Some(play) = reader.gameplay()? {
//!         println!("{} {}x {:.2}%", play.score, play.combo, play.accuracy);
//!     }
//! }
//! # Ok::<(), osu_memory_reader::Error>(())
//! ```
//!
//! # Clients
//!
//! [`OsuReader::attach`] takes the [`Clients`] to look for:
//! [`Clients::STABLE`], [`Clients::LAZER`] or [`Clients::ALL`]. The reader is
//! an enum of a [`StableReader`] or a [`LazerReader`]; the methods below work
//! on both, and the few that only one client has are on its own reader. To
//! read both clients at the same time, attach to each process returned by
//! [`OsuReader::find`].
//!
//! Each client has a cargo feature, `stable` and `lazer`, both on by default;
//! turning one off leaves its code out of the build.
//!
//! osu! lazer support is in progress: [`LazerReader`] reads the screen, song
//! position and length, menu mods, chat, and the beatmap with its files; the
//! other methods return [`Error::Unsupported`] until they are implemented.
//!
//! lazer moves its fields with every release, so it needs the offsets of the
//! running version ([`LazerOffsets`]): the newest ones are bundled, others are
//! read from a cache folder or, with the `lazer-download` feature, downloaded
//! from tosu's servers.
//!
//! # What can be read
//!
//! Every piece of data has its own method on [`OsuReader`], which reads only
//! that from memory. Call the ones you need, as often as you need them.
//!
//! | Method | Data | Available |
//! |---|---|---|
//! | [`status`](OsuReader::status) | Current screen ([`GameState`]) | Always |
//! | [`play_time`](OsuReader::play_time), [`StableReader::game_time`] | Song position, game clock (stable only) | Always |
//! | [`menu_mods`](OsuReader::menu_mods) | Mods selected in song select | Always |
//! | [`beatmap`](OsuReader::beatmap), [`beatmap_paths`](OsuReader::beatmap_paths) | Selected beatmap and its files | A beatmap is loaded |
//! | [`audio_length`](OsuReader::audio_length) | Song length | A song is loaded |
//! | [`audio_spectrum`](OsuReader::audio_spectrum) | Live spectrum of the music | [`GameState::Menu`] |
//! | [`user`](OsuReader::user) | Logged-in user's profile | Always |
//! | [`gameplay`](OsuReader::gameplay) | Score, combo, judgements, HP | [`GameState::Play`] |
//! | [`key_overlay`](OsuReader::key_overlay), [`hit_errors`](OsuReader::hit_errors) | Key presses, timing errors | [`GameState::Play`] |
//! | [`leaderboard`](OsuReader::leaderboard) | In-game leaderboard | [`GameState::Play`] |
//! | [`result_screen`](OsuReader::result_screen) | The finished score | [`GameState::ResultScreen`] |
//! | [`settings`](OsuReader::settings), [`mania_scroll_speed`](OsuReader::mania_scroll_speed) | Settings and keybinds | Always |
//! | [`StableReader::skin_folder`], [`chat_status`](OsuReader::chat_status), [`is_interface_visible`](OsuReader::is_interface_visible), [`is_watching_replay`](OsuReader::is_watching_replay) | UI state | Always |
//! | [`StableReader::tourney`], [`StableReader::tourney_chat`] | Tournament manager (stable only) | [`GameState::Tourney`] (manager client) |
//! | [`StableReader::spectating_user`] | Watched player (stable only) | Tournament spectator clients |
//!
//! Methods tied to a screen check [`status`](OsuReader::status) themselves
//! and return `Ok(None)` when the game isn't on it: the game reuses those
//! objects for other screens, so reading them elsewhere would give garbage.
//!
//! Helpers that tosu computes on top of the raw values are available too:
//! [`Hits::accuracy`], [`Hits::grade`], [`unstable_rate`] and [`BassDensity`].
//!
//! # Polling
//!
//! The reader does not run anything in the background. Call the methods
//! periodically (every 100–500 ms is plenty for most data; tosu reads the
//! fast-changing ones every few milliseconds) and compare
//! [`Beatmap::checksum`] to detect a new selection. See `examples/watch.rs`
//! for a loop that also handles the game starting and closing, and
//! `examples/dump.rs` for every method at once.
//!
//! [`OsuReader`] is `Send + Sync`, so it can live in a background thread or in
//! shared application state.
//!
//! # Errors
//!
//! [`Error::ReadMemory`] and [`Error::Inconsistent`] can happen for a moment
//! while the game moves objects in memory (e.g. while changing screens): read
//! again.
//! [`Error::PatternNotFound`] means the memory signature that method needs
//! wasn't found: some only exist in certain clients (the tournament ones) or
//! after the game has used that feature once. The next call that needs a
//! missing signature searches the game's code memory again, which blocks it
//! for a fraction of a second (around 0.1 s); after a failed search the next
//! one waits 5 seconds, doubling up to a minute, so polling such a method
//! stays cheap.
//!
//! # Platforms and permissions
//!
//! - **Windows**: reads with `ReadProcessMemory`. If osu! runs as
//!   administrator, the reading program must too.
//! - **Linux** (osu! under Wine, e.g. osu-winello): reads with
//!   `process_vm_readv`. Depending on the kernel's `ptrace_scope` setting it
//!   may require `sudo` or `setcap cap_sys_ptrace=eip` on the binary.
//!
//! # Features
//!
//! - `serde`: derives `Serialize` and `Deserialize` on all the data types
//!   and, with `difficulty`, `BeatmapAttributes` and `Bpm`. Struct fields are
//!   renamed to camelCase, which suits JavaScript frontends (e.g. Tauri).
//! - `difficulty`: adds `attributes`, which reads the `.osu` file with
//!   [rosu-pp](https://docs.rs/rosu-pp) to get the star rating, BPM,
//!   original mode and key count. Off by default to keep the reader light.

#![warn(missing_docs)]

#[cfg(not(any(feature = "stable", feature = "lazer")))]
compile_error!("enable at least one of the `stable` and `lazer` features");

mod macros;

mod audio;
mod beatmap;
mod client;
#[cfg(feature = "stable")]
mod country;
#[cfg(feature = "difficulty")]
mod difficulty;
mod error;
mod gameplay;
#[cfg(feature = "lazer")]
mod lazer;
mod leaderboard;
mod mods;
mod paths;
mod pattern;
mod process;
mod reader;
mod result_screen;
mod settings;
#[cfg(feature = "stable")]
mod stable;
mod state;
mod tourney;
mod user;

pub use audio::{BassDensity, SPECTRUM_BANDS};
pub use beatmap::{Beatmap, RankedStatus, Ruleset};
pub use client::{Client, Clients, GameProcess};
#[cfg(feature = "difficulty")]
pub use difficulty::{BeatmapAttributes, Bpm, attributes, attributes_from_path};
pub use error::{Error, Result};
pub use gameplay::{Gameplay, Grade, Hits, KeyOverlay, KeyState, unstable_rate};
#[cfg(feature = "lazer")]
pub use lazer::{LazerOffsets, LazerReader};
pub use leaderboard::{Leaderboard, LeaderboardEntry};
pub use mods::Mods;
pub use paths::BeatmapPaths;
pub use reader::OsuReader;
pub use result_screen::ResultScreen;
pub use settings::{
    AudioSettings, BackgroundSettings, ClientSettings, CursorSettings, GroupType, Keybinds, LeaderboardType,
    ManiaSettings, MouseSettings, ProgressBarType, ReleaseStream, ResolutionSettings, ScoreMeterSettings,
    ScoreMeterType, Settings, SkinSettings, SortType, VirtualKey,
};
#[cfg(feature = "stable")]
pub use stable::StableReader;
pub use state::{ChatStatus, GameState};
pub use tourney::{ChatMessage, Tourney, TourneyTeam, TourneyUser};
pub use user::{BanchoStatus, LoginStatus, User};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reader_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<OsuReader>();
        #[cfg(feature = "stable")]
        assert_send_sync::<StableReader>();
        #[cfg(feature = "lazer")]
        assert_send_sync::<LazerReader>();
    }

    #[test]
    fn ruleset_ids_round_trip() {
        for ruleset in [Ruleset::Osu, Ruleset::Taiko, Ruleset::Fruits, Ruleset::Mania] {
            assert_eq!(Ruleset::from_id(ruleset.id()), Some(ruleset));
        }
        assert_eq!(Ruleset::from_id(9), None);
    }

    #[test]
    fn ranked_status_from_raw() {
        assert_eq!(RankedStatus::from_raw(4), RankedStatus::Ranked);
        assert_eq!(RankedStatus::from_raw(3), RankedStatus::Unknown);
    }

    #[test]
    fn raw_enums_keep_unknown_values() {
        assert_eq!(GameState::from_raw(5), GameState::SelectPlay);
        assert_eq!(GameState::from_raw(99), GameState::Other(99));
        assert_eq!(GameState::Other(99).raw(), 99);
        assert_eq!(GameState::default(), GameState::Menu);
        assert_eq!(LoginStatus::from_raw(65793), LoginStatus::Connected);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serializes_as_camel_case() {
        let beatmap = Beatmap {
            mode: Some(Ruleset::Mania),
            ranked_status: RankedStatus::NotSubmitted,
            ..Default::default()
        };
        let json = serde_json::to_value(&beatmap).unwrap();
        assert_eq!(json["mode"], "mania");
        assert_eq!(json["rankedStatus"], "notSubmitted");
        assert!(json.get("backgroundFilename").is_some());
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serializes_new_types() {
        assert_eq!(serde_json::to_value(GameState::SelectPlay).unwrap(), "selectPlay");
        assert_eq!(serde_json::to_value(GameState::Other(99)).unwrap(), serde_json::json!({ "other": 99 }));
        assert_eq!(
            serde_json::to_value(Mods::HIDDEN | Mods::DOUBLE_TIME).unwrap(),
            serde_json::json!({ "number": 72, "name": "HDDT" })
        );
        assert_eq!(serde_json::to_value(VirtualKey(90)).unwrap(), serde_json::json!({ "code": 90, "name": "Z" }));
        assert_eq!(serde_json::to_value(Grade::SH).unwrap(), "SH");

        let play = Gameplay { hits: Hits { n_geki: 3, ..Hits::default() }, ..Gameplay::default() };
        let json = serde_json::to_value(&play).unwrap();
        assert_eq!(json["hits"]["nGeki"], 3);
        assert!(json.get("hpSmooth").is_some());

        let back: Mods = serde_json::from_value(serde_json::json!({ "number": 72, "name": "HDDT" })).unwrap();
        assert_eq!(back, Mods::HIDDEN | Mods::DOUBLE_TIME);
    }
}
