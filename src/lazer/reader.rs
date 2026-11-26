// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl

//! The osu! lazer reader.

use std::path::PathBuf;

use crate::process::Process;
use crate::{
    Beatmap, BeatmapPaths, ChatStatus, Client, Error, GameState, Gameplay, KeyOverlay, Leaderboard, Mods, Result,
    ResultScreen, SPECTRUM_BANDS, Settings, User,
};

/// A connection to a running osu! lazer process.
///
/// Created with [`attach`](Self::attach). It stays valid while the game runs;
/// once [`is_running`](Self::is_running) returns `false`, drop it and attach
/// again when the game is back.
pub struct LazerReader {
    pid: u32,
    process: Process,
    game_folder: Option<PathBuf>,
}

/// Methods not read from lazer yet. Each returns [`Error::Unsupported`].
macro_rules! not_yet {
    ($($(#[$meta:meta])* fn $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {
        $(
            $(#[$meta])*
            ///
            /// Not read from lazer yet: returns [`Error::Unsupported`].
            pub fn $name(&self, $($arg: $ty),*) -> Result<$ret> {
                $(let _ = $arg;)*
                Err(Error::Unsupported { client: Client::Lazer, what: stringify!($name) })
            }
        )*
    };
}

impl LazerReader {
    /// Attaches to the first osu! lazer process found.
    ///
    /// # Errors
    ///
    /// - [`Error::ProcessNotFound`] if osu! lazer is not running.
    /// - [`Error::OpenProcess`] if the process can't be read, usually because
    ///   of permissions.
    pub fn attach() -> Result<Self> {
        let pid = Process::find_osu()
            .into_iter()
            .find_map(|(pid, client)| (client == Client::Lazer).then_some(pid))
            .ok_or(Error::ProcessNotFound)?;
        Self::attach_pid(pid)
    }

    /// Attaches to a specific osu! lazer process, e.g. one found with
    /// [`OsuReader::find`](crate::OsuReader::find).
    ///
    /// # Errors
    ///
    /// Same as [`attach`](Self::attach), except [`Error::ProcessNotFound`].
    pub fn attach_pid(pid: u32) -> Result<Self> {
        let process = Process::open(pid)?;
        Ok(Self { pid, process, game_folder: None })
    }

    /// Id of the attached process.
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Whether the attached process is still running.
    pub fn is_running(&self) -> bool {
        self.process.is_alive()
    }

    /// lazer's data folder (the one with `client.realm` and `files`), if set
    /// with [`set_game_folder`](Self::set_game_folder).
    pub fn game_folder(&self) -> Option<PathBuf> {
        self.game_folder.clone()
    }

    /// Overrides the detected lazer data folder.
    pub fn set_game_folder(&mut self, folder: impl Into<PathBuf>) {
        self.game_folder = Some(folder.into());
    }

    not_yet! {
        /// Screen the game is on.
        fn status() -> GameState;
        /// Position of the song in milliseconds.
        fn play_time() -> i32;
        /// Mods selected in song select.
        fn menu_mods() -> Mods;
        /// Visibility of the chat.
        fn chat_status() -> ChatStatus;
        /// Whether the gameplay interface is shown.
        fn is_interface_visible() -> bool;
        /// Whether the play on screen is a replay.
        fn is_watching_replay() -> bool;
        /// Whether the replay interface is hidden.
        fn is_replay_ui_hidden() -> bool;
        /// The beatmap currently selected.
        fn beatmap() -> Option<Beatmap>;
        /// Folder where lazer stores the beatmap files.
        fn songs_folder() -> PathBuf;
        /// Full paths on disk of `beatmap`'s files.
        fn beatmap_paths(beatmap: &Beatmap) -> BeatmapPaths;
        /// Length of the loaded song in milliseconds.
        fn audio_length() -> f64;
        /// Live spectrum of the music.
        fn audio_spectrum() -> Option<[f32; SPECTRUM_BANDS]>;
        /// Profile of the logged-in user.
        fn user() -> Option<User>;
        /// The play in progress.
        fn gameplay() -> Option<Gameplay>;
        /// Key presses of the play in progress.
        fn key_overlay() -> Option<KeyOverlay>;
        /// Timing errors of the hits so far in the play, starting at `start`.
        fn hit_errors(start: usize) -> Option<Vec<i32>>;
        /// The leaderboard of the play.
        fn leaderboard() -> Option<Leaderboard>;
        /// The score on the results screen.
        fn result_screen() -> Option<ResultScreen>;
        /// Game settings and keybinds.
        fn settings() -> Settings;
        /// osu!mania scroll speed in use.
        fn mania_scroll_speed() -> i32;
    }
}

impl std::fmt::Debug for LazerReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LazerReader").field("pid", &self.pid).finish_non_exhaustive()
    }
}
