// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl

//! [`OsuReader`]: one type for whichever client is running.

use std::path::PathBuf;

#[cfg(feature = "lazer")]
use crate::LazerReader;
#[cfg(feature = "stable")]
use crate::StableReader;
use crate::process::Process;
use crate::{
    Beatmap, BeatmapPaths, ChatStatus, Client, Clients, Error, GameProcess, GameState, Gameplay, KeyOverlay,
    Leaderboard, Mods, Result, ResultScreen, SPECTRUM_BANDS, Settings, User,
};

/// A connection to a running osu! process, stable or lazer.
///
/// Created with [`attach`](Self::attach), choosing which clients to look for.
/// The data methods are the same for both clients and return the same types.
/// The few that only one client has are on [`StableReader`] and
/// [`LazerReader`]: reach them with [`as_stable`](Self::as_stable) and
/// [`as_lazer`](Self::as_lazer), or match on the enum.
///
/// It stays valid while the game runs; once
/// [`is_running`](Self::is_running) returns `false`, drop it and attach again
/// when the game is back.
///
/// Calling a method costs one `match` over the variant, with no allocation or
/// dynamic dispatch. Building the crate without the `stable` or `lazer`
/// feature removes that variant and all its code.
#[derive(Debug)]
#[non_exhaustive]
// Not boxed: a reader is built once and rarely moved, so the unused bytes
// don't matter, while a box would add a pointer hop to every call.
#[allow(clippy::large_enum_variant)]
pub enum OsuReader {
    /// osu! stable.
    #[cfg(feature = "stable")]
    Stable(StableReader),
    /// osu! lazer.
    #[cfg(feature = "lazer")]
    Lazer(LazerReader),
}

/// Calls the same method on whichever reader `self` holds.
macro_rules! dispatch {
    ($self:expr, $reader:ident => $call:expr) => {
        match $self {
            #[cfg(feature = "stable")]
            OsuReader::Stable($reader) => $call,
            #[cfg(feature = "lazer")]
            OsuReader::Lazer($reader) => $call,
        }
    };
}

/// Defines methods that forward to the reader of the running client.
macro_rules! forward {
    ($($(#[$meta:meta])* fn $name:ident(&self $(, $arg:ident: $ty:ty)*) -> $ret:ty;)*) => {
        $(
            $(#[$meta])*
            pub fn $name(&self $(, $arg: $ty)*) -> $ret {
                dispatch!(self, r => r.$name($($arg),*))
            }
        )*
    };
}

impl OsuReader {
    /// Running osu! processes of the given clients, e.g.
    /// `OsuReader::find(Clients::ALL)`. A stable tournament has one process per
    /// client (the manager and each spectator).
    ///
    /// Clients whose cargo feature is off are never returned.
    pub fn find(clients: Clients) -> Vec<GameProcess> {
        Process::find_osu()
            .into_iter()
            .filter(|&(_, client)| clients.contains(client) && client.is_enabled())
            .map(|(pid, client)| GameProcess { pid, client })
            .collect()
    }

    /// Attaches to the first running process of the given clients.
    ///
    /// ```no_run
    /// use osu_memory_reader::{Clients, OsuReader};
    ///
    /// let reader = OsuReader::attach(Clients::ALL)?; // stable or lazer
    /// let lazer = OsuReader::attach(Clients::LAZER)?; // only lazer
    /// # Ok::<(), osu_memory_reader::Error>(())
    /// ```
    ///
    /// To read both clients at once, attach to each process returned by
    /// [`find`](Self::find) with [`attach_process`](Self::attach_process).
    ///
    /// Attaching to stable scans the game memory, which takes a moment
    /// (typically well under a second), so call it once and keep the reader.
    ///
    /// # Errors
    ///
    /// - [`Error::ProcessNotFound`] if none of those clients is running.
    /// - [`Error::PatternNotFound`] if the game is still loading; retry later.
    /// - [`Error::OpenProcess`] or [`Error::ReadMemory`] if the process can't
    ///   be read, usually because of permissions.
    pub fn attach(clients: Clients) -> Result<Self> {
        let process = Self::find(clients).into_iter().next().ok_or(Error::ProcessNotFound)?;
        Self::attach_process(process)
    }

    /// Attaches to a process returned by [`find`](Self::find).
    ///
    /// # Errors
    ///
    /// Same as [`attach`](Self::attach), except [`Error::ProcessNotFound`];
    /// [`Error::Unsupported`] if the client's cargo feature is off.
    pub fn attach_process(process: GameProcess) -> Result<Self> {
        match process.client {
            #[cfg(feature = "stable")]
            Client::Stable => StableReader::attach_pid(process.pid).map(Self::Stable),
            #[cfg(feature = "lazer")]
            Client::Lazer => LazerReader::attach_pid(process.pid).map(Self::Lazer),
            #[allow(unreachable_patterns)]
            client => Err(Error::Unsupported { client, what: "attach" }),
        }
    }

    /// Attaches to a specific process, detecting which client it runs.
    ///
    /// # Errors
    ///
    /// Same as [`attach_process`](Self::attach_process);
    /// [`Error::ProcessNotFound`] if the process doesn't exist.
    pub fn attach_pid(pid: u32) -> Result<Self> {
        let client = Process::client(pid).ok_or(Error::ProcessNotFound)?;
        Self::attach_process(GameProcess { pid, client })
    }

    /// Client of the attached process.
    pub fn client(&self) -> Client {
        match self {
            #[cfg(feature = "stable")]
            Self::Stable(_) => Client::Stable,
            #[cfg(feature = "lazer")]
            Self::Lazer(_) => Client::Lazer,
        }
    }

    /// The stable reader, for what only stable has (tournament clients, game
    /// clock, skin folder). `None` when attached to lazer.
    #[cfg(feature = "stable")]
    pub fn as_stable(&self) -> Option<&StableReader> {
        match self {
            Self::Stable(reader) => Some(reader),
            #[allow(unreachable_patterns)]
            _ => None,
        }
    }

    /// The lazer reader. `None` when attached to stable.
    #[cfg(feature = "lazer")]
    pub fn as_lazer(&self) -> Option<&LazerReader> {
        match self {
            Self::Lazer(reader) => Some(reader),
            #[allow(unreachable_patterns)]
            _ => None,
        }
    }

    /// Overrides the detected game folder: the installation folder in stable,
    /// the data folder in lazer.
    pub fn set_game_folder(&mut self, folder: impl Into<PathBuf>) {
        dispatch!(self, r => r.set_game_folder(folder))
    }

    forward! {
        /// Id of the attached process.
        fn pid(&self) -> u32;

        /// Whether the attached process is still running.
        fn is_running(&self) -> bool;

        // --- Game state ---

        /// Screen the game is on.
        fn status(&self) -> Result<GameState>;

        /// Position of the song in milliseconds. Negative during the lead-in.
        fn play_time(&self) -> Result<i32>;

        /// Mods selected in song select. During a play, use
        /// [`Gameplay::mods`] instead: it also reflects multiplayer and replays.
        fn menu_mods(&self) -> Result<Mods>;

        /// Visibility of the chat.
        fn chat_status(&self) -> Result<ChatStatus>;

        /// Whether the gameplay interface is shown (toggled with Shift+Tab).
        fn is_interface_visible(&self) -> Result<bool>;

        /// Whether the play on screen is a replay.
        fn is_watching_replay(&self) -> Result<bool>;

        /// Whether the replay interface is hidden. Always `false` outside replays.
        fn is_replay_ui_hidden(&self) -> Result<bool>;

        // --- Beatmap ---

        /// The beatmap currently selected, or `None` if the game hasn't loaded one yet.
        ///
        /// # Errors
        ///
        /// [`Error::ReadMemory`] if the memory couldn't be read, or
        /// [`Error::Inconsistent`] if the game was moving the beatmap in memory
        /// and what was read is not valid. Both happen for a moment while the game
        /// changes beatmaps or screens; read again.
        fn beatmap(&self) -> Result<Option<Beatmap>>;

        /// The game folder: osu! stable's installation folder, or lazer's data
        /// folder.
        ///
        /// For stable, in order of priority: the folder set with
        /// [`set_game_folder`](Self::set_game_folder), the `OSU_PATH`
        /// environment variable, and automatic detection (the executable's folder
        /// on Windows; the process working directory or osu-winello's `osupath`
        /// on Linux).
        fn game_folder(&self) -> Option<PathBuf>;

        /// Full path of the folder with the beatmap files: stable's songs
        /// folder (`BeatmapDirectory` in the settings), lazer's `files` folder.
        ///
        /// # Errors
        ///
        /// - [`Error::GameFolderNotFound`] if the game folder can't be determined.
        /// - [`Error::ReadMemory`] if the settings couldn't be read.
        fn songs_folder(&self) -> Result<PathBuf>;

        /// Full paths on disk of `beatmap`'s files and folders.
        ///
        /// In stable the songs folder is read from the game settings each time,
        /// so changes to `BeatmapDirectory` are picked up. Under Wine, Windows
        /// paths such as `D:\Songs` are translated through the prefix's drive
        /// mappings.
        ///
        /// # Errors
        ///
        /// - [`Error::GameFolderNotFound`] if the game folder can't be determined.
        /// - [`Error::ReadMemory`] if the settings couldn't be read.
        fn beatmap_paths(&self, beatmap: &Beatmap) -> Result<BeatmapPaths>;

        /// Length of the loaded song in milliseconds.
        fn audio_length(&self) -> Result<f64>;

        /// Live spectrum of the music, in [`SPECTRUM_BANDS`] bands from low to
        /// high frequencies. Feed it to [`BassDensity`](crate::BassDensity) for
        /// tosu's bass density. `None` outside [`GameState::Menu`].
        fn audio_spectrum(&self) -> Result<Option<[f32; SPECTRUM_BANDS]>>;

        // --- User ---

        /// Profile of the logged-in user, or `None` before the game creates it.
        fn user(&self) -> Result<Option<User>>;

        // --- Play ---

        /// The play in progress, including replays and spectating. `None`
        /// outside [`GameState::Play`].
        fn gameplay(&self) -> Result<Option<Gameplay>>;

        /// Key presses of the play in progress. `None` outside
        /// [`GameState::Play`], and in modes without a key overlay.
        fn key_overlay(&self) -> Result<Option<KeyOverlay>>;

        /// Timing errors of the hits so far in the play, in milliseconds
        /// (negative is early), starting at index `start`.
        ///
        /// To read only new errors, pass the number you already have:
        ///
        /// ```no_run
        /// # use osu_memory_reader::{Clients, OsuReader};
        /// # let reader = OsuReader::attach(Clients::ALL)?;
        /// let mut errors = Vec::new();
        /// if let Some(new) = reader.hit_errors(errors.len())? {
        ///     errors.extend(new);
        /// }
        /// # Ok::<(), osu_memory_reader::Error>(())
        /// ```
        ///
        /// The list starts again with each play or retry. `None` outside
        /// [`GameState::Play`].
        fn hit_errors(&self, start: usize) -> Result<Option<Vec<i32>>>;

        /// The leaderboard on the left of the play. `None` outside
        /// [`GameState::Play`].
        fn leaderboard(&self) -> Result<Option<Leaderboard>>;

        /// The score on the results screen. `None` outside
        /// [`GameState::ResultScreen`].
        fn result_screen(&self) -> Result<Option<ResultScreen>>;

        // --- Settings ---

        /// Game settings and keybinds.
        ///
        /// This reads a few hundred values, so poll it every few seconds at
        /// most, not every frame.
        fn settings(&self) -> Result<Settings>;

        /// osu!mania scroll speed in use, including per-beatmap speeds in
        /// stable.
        fn mania_scroll_speed(&self) -> Result<i32>;
    }
}
