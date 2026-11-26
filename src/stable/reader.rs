// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl

//! The osu! stable reader.

use std::env;
use std::path::PathBuf;

use super::{Addresses, audio, beatmap, gameplay, leaderboard, paths, result_screen, settings, state, tourney, user};
use crate::process::Process;
use crate::{
    Beatmap, BeatmapPaths, ChatMessage, ChatStatus, Client, Error, GameState, Gameplay, KeyOverlay, Leaderboard, Mods,
    Result, ResultScreen, SPECTRUM_BANDS, Settings, Tourney, TourneyUser, User,
};

/// A connection to a running osu! stable process.
///
/// Created with [`attach`](Self::attach). It stays valid while the game runs;
/// once [`is_running`](Self::is_running) returns `false`, drop it and attach
/// again when the game is back.
pub struct StableReader {
    pid: u32,
    process: Process,
    addresses: Addresses,
    game_folder: Option<PathBuf>,
}

impl StableReader {
    /// Attaches to the first osu! stable process found.
    ///
    /// This scans the game memory, which takes a moment (typically well under
    /// a second), so call it once and keep the reader.
    ///
    /// # Errors
    ///
    /// - [`Error::ProcessNotFound`] if osu! stable is not running.
    /// - [`Error::PatternNotFound`] if the game is still loading; retry later.
    /// - [`Error::OpenProcess`] or [`Error::ReadMemory`] if the process can't
    ///   be read, usually because of permissions.
    pub fn attach() -> Result<Self> {
        let pid = Process::find_osu()
            .into_iter()
            .find_map(|(pid, client)| (client == Client::Stable).then_some(pid))
            .ok_or(Error::ProcessNotFound)?;
        Self::attach_pid(pid)
    }

    /// Attaches to a specific osu! stable process, e.g. one found with
    /// [`OsuReader::find`](crate::OsuReader::find). A tournament has one per
    /// client (the manager and each spectator).
    ///
    /// # Errors
    ///
    /// Same as [`attach`](Self::attach), except [`Error::ProcessNotFound`].
    pub fn attach_pid(pid: u32) -> Result<Self> {
        let process = Process::open(pid)?;
        let addresses = Addresses::scan(&process)?;
        Ok(Self { pid, process, addresses, game_folder: None })
    }

    /// Id of the attached process.
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Whether the attached process is still running.
    pub fn is_running(&self) -> bool {
        self.process.is_alive()
    }

    // --- Game state ---

    /// Screen the game is on.
    pub fn status(&self) -> Result<GameState> {
        state::status(&self.process, &self.addresses)
    }

    /// Position of the song in milliseconds. Negative during the lead-in.
    pub fn play_time(&self) -> Result<i32> {
        state::play_time(&self.process, &self.addresses)
    }

    /// The game's internal clock in milliseconds.
    pub fn game_time(&self) -> Result<i32> {
        state::game_time(&self.process, &self.addresses)
    }

    /// Mods selected in song select. During a play, use
    /// [`Gameplay::mods`] instead: it also reflects multiplayer and replays.
    pub fn menu_mods(&self) -> Result<Mods> {
        state::menu_mods(&self.process, &self.addresses)
    }

    /// Visibility of the chat.
    pub fn chat_status(&self) -> Result<ChatStatus> {
        state::chat_status(&self.process, &self.addresses)
    }

    /// Whether the gameplay interface is shown (toggled with Shift+Tab).
    pub fn is_interface_visible(&self) -> Result<bool> {
        state::is_interface_visible(&self.process, &self.addresses)
    }

    /// Whether the play on screen is a replay.
    pub fn is_watching_replay(&self) -> Result<bool> {
        state::is_watching_replay(&self.process, &self.addresses)
    }

    /// Whether the replay interface is hidden. Always `false` outside replays.
    pub fn is_replay_ui_hidden(&self) -> Result<bool> {
        state::is_replay_ui_hidden(&self.process, &self.addresses)
    }

    /// Folder name of the skin in use, inside the game's `Skins` folder.
    pub fn skin_folder(&self) -> Result<String> {
        state::skin_folder(&self.process, &self.addresses)
    }

    // --- Beatmap ---

    /// The beatmap currently selected, or `None` if the game hasn't loaded one yet.
    ///
    /// # Errors
    ///
    /// [`Error::ReadMemory`] if the memory couldn't be read, or
    /// [`Error::Inconsistent`] if the game was moving the beatmap in memory
    /// and what was read is not valid. Both happen for a moment while the game
    /// changes beatmaps or screens; read again.
    pub fn beatmap(&self) -> Result<Option<Beatmap>> {
        beatmap::read(&self.process, &self.addresses)
    }

    /// osu! installation folder.
    ///
    /// In order of priority: the folder set with
    /// [`set_game_folder`](Self::set_game_folder), the `OSU_PATH`
    /// environment variable, and automatic detection (the executable's folder
    /// on Windows; the process working directory or osu-winello's `osupath`
    /// on Linux).
    pub fn game_folder(&self) -> Option<PathBuf> {
        self.game_folder
            .clone()
            .or_else(|| env::var_os("OSU_PATH").map(PathBuf::from))
            .or_else(|| self.process.game_folder())
    }

    /// Overrides the detected osu! installation folder.
    pub fn set_game_folder(&mut self, folder: impl Into<PathBuf>) {
        self.game_folder = Some(folder.into());
    }

    /// Full path of the songs folder (`BeatmapDirectory` in the settings).
    ///
    /// # Errors
    ///
    /// - [`Error::GameFolderNotFound`] if the game folder can't be determined.
    /// - [`Error::ReadMemory`] if the settings couldn't be read.
    pub fn songs_folder(&self) -> Result<PathBuf> {
        let game = self.game_folder().ok_or(Error::GameFolderNotFound)?;
        let songs = state::songs_folder(&self.process, &self.addresses)?;
        Ok(paths::songs_folder(&self.process, &game, &songs))
    }

    /// Full paths on disk of `beatmap`'s files and folders.
    ///
    /// The songs folder is read from the game settings each time, so changes
    /// to `BeatmapDirectory` are picked up. Under Wine, Windows paths such as
    /// `D:\Songs` are translated through the prefix's drive mappings.
    ///
    /// # Errors
    ///
    /// - [`Error::GameFolderNotFound`] if the game folder can't be determined.
    /// - [`Error::ReadMemory`] if the settings couldn't be read.
    pub fn beatmap_paths(&self, beatmap: &Beatmap) -> Result<BeatmapPaths> {
        let game = self.game_folder().ok_or(Error::GameFolderNotFound)?;
        let songs = state::songs_folder(&self.process, &self.addresses)?;
        Ok(paths::resolve(&self.process, game, &songs, beatmap))
    }

    /// Length of the loaded song in milliseconds.
    pub fn audio_length(&self) -> Result<f64> {
        state::audio_length(&self.process, &self.addresses)
    }

    /// Live spectrum of the music, in [`SPECTRUM_BANDS`] bands from low to
    /// high frequencies. Feed it to [`BassDensity`](crate::BassDensity) for tosu's bass density.
    /// `None` outside [`GameState::Menu`], the only screen that exposes it.
    pub fn audio_spectrum(&self) -> Result<Option<[f32; SPECTRUM_BANDS]>> {
        audio::read_spectrum(&self.process, &self.addresses)
    }

    // --- User ---

    /// Profile of the logged-in user, or `None` before the game creates it.
    pub fn user(&self) -> Result<Option<User>> {
        user::read(&self.process, &self.addresses)
    }

    // --- Play ---

    /// The play in progress, including replays and spectating. `None`
    /// outside [`GameState::Play`].
    pub fn gameplay(&self) -> Result<Option<Gameplay>> {
        gameplay::read(&self.process, &self.addresses)
    }

    /// Key presses of the play in progress. `None` outside
    /// [`GameState::Play`], and in taiko and mania, which have no key
    /// overlay.
    pub fn key_overlay(&self) -> Result<Option<KeyOverlay>> {
        gameplay::read_key_overlay(&self.process, &self.addresses)
    }

    /// Timing errors of the hits so far in the play, in milliseconds
    /// (negative is early), starting at index `start`.
    ///
    /// To read only new errors, pass the number you already have:
    ///
    /// ```no_run
    /// # let reader = osu_memory_reader::StableReader::attach()?;
    /// let mut errors = Vec::new();
    /// if let Some(new) = reader.hit_errors(errors.len())? {
    ///     errors.extend(new);
    /// }
    /// # Ok::<(), osu_memory_reader::Error>(())
    /// ```
    ///
    /// The list starts again with each play or retry. `None` outside
    /// [`GameState::Play`].
    pub fn hit_errors(&self, start: usize) -> Result<Option<Vec<i32>>> {
        gameplay::read_hit_errors(&self.process, &self.addresses, start)
    }

    /// The leaderboard on the left of the play. `None` outside
    /// [`GameState::Play`].
    pub fn leaderboard(&self) -> Result<Option<Leaderboard>> {
        leaderboard::read(&self.process, &self.addresses)
    }

    /// The score on the results screen. `None` outside
    /// [`GameState::ResultScreen`].
    pub fn result_screen(&self) -> Result<Option<ResultScreen>> {
        result_screen::read(&self.process, &self.addresses)
    }

    // --- Settings ---

    /// Game settings and keybinds.
    ///
    /// This reads a few hundred values, so poll it every few seconds at
    /// most, not every frame.
    pub fn settings(&self) -> Result<Settings> {
        settings::read(&self.process, &self.addresses)
    }

    /// osu!mania scroll speed in use. Unlike
    /// [`ManiaSettings::scroll_speed`](crate::ManiaSettings::scroll_speed), it reflects per-beatmap speeds.
    ///
    /// # Errors
    ///
    /// [`Error::PatternNotFound`] until the game has played a mania map.
    pub fn mania_scroll_speed(&self) -> Result<i32> {
        settings::mania_scroll_speed(&self.process, &self.addresses)
    }

    // --- Tournament ---

    /// State of the tournament manager client (`osu! -tournament`). `None`
    /// outside [`GameState::Tourney`].
    pub fn tourney(&self) -> Result<Option<Tourney>> {
        tourney::read(&self.process, &self.addresses)
    }

    /// Messages of the `#multiplayer` channel in the tournament manager.
    /// `None` outside [`GameState::Tourney`] or if the channel isn't open.
    /// Returns the whole channel each time.
    pub fn tourney_chat(&self) -> Result<Option<Vec<ChatMessage>>> {
        tourney::read_chat(&self.process, &self.addresses)
    }

    /// The user a tournament spectator client is watching, or `None` if its
    /// slot is empty.
    pub fn spectating_user(&self) -> Result<Option<TourneyUser>> {
        tourney::read_spectating_user(&self.process, &self.addresses)
    }
}

impl std::fmt::Debug for StableReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StableReader").field("pid", &self.pid).finish_non_exhaustive()
    }
}
