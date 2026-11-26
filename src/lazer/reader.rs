// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl

//! The osu! lazer reader.

use std::path::PathBuf;

use super::beatmap::BeatmapCache;
use super::game::{Game, GameBase};
use super::mods::ModTables;
use super::offsets::{self, LazerOffsets};
use super::state;
use crate::process::Process;
use crate::process::dotnet::DotNet64;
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
    version: Option<String>,
    offsets: LazerOffsets,
    game: GameBase,
    beatmap: BeatmapCache,
    mods: ModTables,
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
    /// Reads the game's version and loads its offsets (see
    /// [`LazerOffsets::load`]), then searches the game memory for the game
    /// object, which takes a moment (around a second), so call it once and
    /// keep the reader.
    ///
    /// # Errors
    ///
    /// - [`Error::ProcessNotFound`] if osu! lazer is not running.
    /// - [`Error::OffsetsUnavailable`] if there are no offsets for the running
    ///   version yet.
    /// - [`Error::PatternNotFound`] if the game is still loading; retry later.
    /// - [`Error::OpenProcess`] or [`Error::ReadMemory`] if the process can't
    ///   be read, usually because of permissions.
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
        let version = offsets::game_version(&process);
        // Without a version, the bundled offsets are tried: the game object's
        // check fails if they don't fit, so they can't read garbage.
        let offsets = match &version {
            Some(version) => LazerOffsets::load(version)?,
            None => LazerOffsets::bundled(),
        };
        Self::attach_with(pid, process, version, offsets)
    }

    /// Attaches to a specific osu! lazer process with offsets of your own,
    /// e.g. from a file loaded with [`LazerOffsets::from_json`].
    ///
    /// # Errors
    ///
    /// Same as [`attach_pid`](Self::attach_pid), except
    /// [`Error::OffsetsUnavailable`]; [`Error::PatternNotFound`] also when the
    /// offsets don't fit the running version.
    pub fn attach_pid_with_offsets(pid: u32, offsets: LazerOffsets) -> Result<Self> {
        let process = Process::open(pid)?;
        let version = offsets::game_version(&process);
        Self::attach_with(pid, process, version, offsets)
    }

    fn attach_with(pid: u32, process: Process, version: Option<String>, offsets: LazerOffsets) -> Result<Self> {
        let game = GameBase::find(&process, &offsets)?;
        Ok(Self {
            pid,
            process,
            version,
            offsets,
            game,
            beatmap: BeatmapCache::default(),
            mods: ModTables::default(),
            game_folder: None,
        })
    }

    /// Version of the running lazer (e.g. `2026.1117.0`), from its
    /// `osu!.deps.json`. `None` if that file couldn't be read.
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// The offsets in use.
    pub fn offsets(&self) -> &LazerOffsets {
        &self.offsets
    }

    /// The game object for this call, checked to still be where it was.
    fn game(&self) -> Result<Game<'_>> {
        Game::read(&self.process, &self.offsets, &self.game)
    }

    /// Id of the attached process.
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Whether the attached process is still running.
    pub fn is_running(&self) -> bool {
        self.process.is_alive()
    }

    /// lazer's data folder, the one with `client.realm` and `files`: the one
    /// set with [`set_game_folder`](Self::set_game_folder), or else the one the
    /// game uses.
    pub fn game_folder(&self) -> Option<PathBuf> {
        if let Some(folder) = &self.game_folder {
            return Some(folder.clone());
        }
        let g = self.game().ok()?;
        let f = &self.offsets.fields;
        let storage = g.ptr(f.osu_game_base.storage).ok()?;
        let underlying = self.process.read_ptr(storage + f.wrapped_storage.underlying_storage).ok()?;
        let path = self.process.read_cs_string_ptr(underlying + f.storage.base_path).ok()?;
        (!path.is_empty()).then(|| self.process.host_path(&path))
    }

    /// Screen the game is on. lazer's screens are mapped to stable's
    /// [`GameState`] as tosu does: `Play` (also while loading the play),
    /// `SelectPlay`, `ResultScreen`, `Edit`, `SelectMulti` (the multiplayer
    /// lounge), `Lobby` (in a multiplayer room), and `Menu` for the rest.
    pub fn status(&self) -> Result<GameState> {
        state::status(&self.game()?)
    }

    /// Position of the song in milliseconds.
    pub fn play_time(&self) -> Result<i32> {
        state::play_time(&self.game()?)
    }

    /// Mods selected in song select. Only the mods stable also has are
    /// included.
    pub fn menu_mods(&self) -> Result<Mods> {
        self.mods.menu_mods(&self.game()?, self.version.as_deref())
    }

    /// Visibility of the chat.
    pub fn chat_status(&self) -> Result<ChatStatus> {
        state::chat_status(&self.game()?)
    }

    /// The beatmap currently selected, or `None` if the game hasn't loaded one
    /// yet.
    ///
    /// Its [`folder`](Beatmap::folder) is empty: lazer keeps files by hash,
    /// not in folders. [`filename`](Beatmap::filename) and the audio and
    /// background names are the original ones; use
    /// [`beatmap_paths`](Self::beatmap_paths) for the files on disk.
    pub fn beatmap(&self) -> Result<Option<Beatmap>> {
        self.beatmap.read(&self.game()?)
    }

    /// lazer's `files` folder, where it keeps the beatmap files.
    ///
    /// # Errors
    ///
    /// [`Error::GameFolderNotFound`] if the data folder can't be determined.
    pub fn songs_folder(&self) -> Result<PathBuf> {
        Ok(self.game_folder().ok_or(Error::GameFolderNotFound)?.join("files"))
    }

    /// Full paths on disk of `beatmap`'s files, in lazer's file store
    /// (`files/a/ab/abcdef...`). [`folder`](BeatmapPaths::folder) and
    /// [`songs`](BeatmapPaths::songs) are both the `files` folder.
    ///
    /// # Errors
    ///
    /// - [`Error::Inconsistent`] if `beatmap` is no longer the selected one:
    ///   lazer only has the file list of the selected beatmap at hand.
    /// - [`Error::GameFolderNotFound`] if the data folder can't be determined.
    pub fn beatmap_paths(&self, beatmap: &Beatmap) -> Result<BeatmapPaths> {
        let data = self.game_folder().ok_or(Error::GameFolderNotFound)?;
        self.beatmap.paths(&self.game()?, data, beatmap)
    }

    /// Length of the loaded song in milliseconds.
    pub fn audio_length(&self) -> Result<f64> {
        state::audio_length(&self.game()?)
    }

    /// Overrides the detected lazer data folder.
    pub fn set_game_folder(&mut self, folder: impl Into<PathBuf>) {
        self.game_folder = Some(folder.into());
    }

    not_yet! {
        /// Whether the gameplay interface is shown.
        fn is_interface_visible() -> bool;
        /// Whether the play on screen is a replay.
        fn is_watching_replay() -> bool;
        /// Whether the replay interface is hidden.
        fn is_replay_ui_hidden() -> bool;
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
