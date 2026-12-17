use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(not(target_family = "wasm"))]
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::card::Difficulty;
use crate::engine::{DEFAULT_TARGET_SCORE, MatchState, MatchStatus};

pub const MAX_RECENT_MATCHES: usize = 50;

#[derive(Debug)]
pub enum StorageError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Backend(String),
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "storage I/O error: {err}"),
            Self::Json(err) => write!(f, "storage JSON error: {err}"),
            Self::Backend(msg) => write!(f, "storage error: {msg}"),
        }
    }
}

impl std::error::Error for StorageError {}

impl From<std::io::Error> for StorageError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<serde_json::Error> for StorageError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}

const fn default_target_score() -> u32 {
    DEFAULT_TARGET_SCORE
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchRecord {
    pub finished_at_unix: u64,
    pub player_score: u32,
    pub wolf_score: u32,
    pub rounds: u32,
    pub player_won: bool,
    pub used_undo: bool,
    pub used_counter: bool,
    #[serde(default)]
    pub difficulty: Difficulty,
    #[serde(default = "default_target_score")]
    pub target_score: u32,
    #[serde(default)]
    pub seed: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerStore {
    pub matches_played: u64,
    pub matches_won: u64,
    pub matches_lost: u64,
    pub rounds_played: u64,
    pub rounds_won: u64,
    pub rounds_lost: u64,
    pub current_win_streak: u64,
    pub best_win_streak: u64,
    pub best_round_score: u32,
    pub recent_matches: Vec<MatchRecord>,
}

impl LedgerStore {
    /// Records a completed match into aggregate statistics and recent history.
    /// Returns `false` if the match is still in progress.
    pub fn record_match(&mut self, state: &MatchState, finished_at_unix: u64) -> bool {
        let player_won = match state.match_status() {
            MatchStatus::InProgress => return false,
            MatchStatus::PlayerWon => true,
            MatchStatus::WolfWon => false,
        };

        self.matches_played += 1;
        if player_won {
            self.matches_won += 1;
            self.current_win_streak += 1;
            if self.current_win_streak > self.best_win_streak {
                self.best_win_streak = self.current_win_streak;
            }
        } else {
            self.matches_lost += 1;
            self.current_win_streak = 0;
        }

        for round in state.round_history() {
            self.rounds_played += 1;
            if round.player_delta > 0 && round.wolf_delta == 0 {
                self.rounds_won += 1;
                if round.player_delta > self.best_round_score {
                    self.best_round_score = round.player_delta;
                }
            } else {
                self.rounds_lost += 1;
            }
        }

        let record = MatchRecord {
            finished_at_unix,
            player_score: state.player_score(),
            wolf_score: state.wolf_score(),
            rounds: state.round_number(),
            player_won,
            used_undo: state.used_undo(),
            used_counter: state.used_counter(),
            difficulty: state.difficulty(),
            target_score: state.target_score(),
            seed: state.seed(),
        };

        self.recent_matches.insert(0, record);
        self.recent_matches.truncate(MAX_RECENT_MATCHES);
        true
    }

    pub fn win_rate_pct(&self) -> f64 {
        if self.matches_played == 0 {
            return 0.0;
        }
        #[allow(clippy::cast_precision_loss)]
        {
            (self.matches_won as f64 / self.matches_played as f64) * 100.0
        }
    }
}

/// Abstract persistence backend for both ledger stats and single-slot quick save.
///
/// Implemented by `FileStorage` on native platforms and designed to be implemented by
/// browser `localStorage` on WebAssembly targets without changing `lobo-core`.
pub trait StorageBackend: fmt::Debug {
    fn load_ledger(&self) -> Result<LedgerStore, StorageError>;
    fn save_ledger(&mut self, ledger: &LedgerStore) -> Result<(), StorageError>;
    fn load_quicksave(&self) -> Result<Option<MatchState>, StorageError>;
    fn save_quicksave(&mut self, state: &MatchState) -> Result<(), StorageError>;
}

/// Native filesystem storage backed by JSON files inside an XDG data directory.
#[derive(Debug, Clone)]
pub struct FileStorage {
    data_dir: PathBuf,
}

impl FileStorage {
    pub const fn new(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }

    pub fn default_xdg() -> Option<Self> {
        default_data_dir().map(Self::new)
    }

    pub fn ledger_path(&self) -> PathBuf {
        self.data_dir.join("ledger.json")
    }

    pub fn quicksave_path(&self) -> PathBuf {
        self.data_dir.join("quicksave.json")
    }
}

fn atomic_write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), StorageError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let payload = serde_json::to_string_pretty(value)?;
    let tmp_name = format!(
        ".{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("data.json")
    );
    let tmp_path = path.with_file_name(tmp_name);
    fs::write(&tmp_path, payload)?;
    fs::rename(&tmp_path, path)?;
    Ok(())
}

impl StorageBackend for FileStorage {
    fn load_ledger(&self) -> Result<LedgerStore, StorageError> {
        match fs::read_to_string(self.ledger_path()) {
            Ok(raw) => Ok(serde_json::from_str(&raw)?),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(LedgerStore::default()),
            Err(err) => Err(StorageError::Io(err)),
        }
    }

    fn save_ledger(&mut self, ledger: &LedgerStore) -> Result<(), StorageError> {
        atomic_write_json(&self.ledger_path(), ledger)
    }

    fn load_quicksave(&self) -> Result<Option<MatchState>, StorageError> {
        match fs::read_to_string(self.quicksave_path()) {
            Ok(raw) => Ok(Some(serde_json::from_str(&raw)?)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(StorageError::Io(err)),
        }
    }

    fn save_quicksave(&mut self, state: &MatchState) -> Result<(), StorageError> {
        atomic_write_json(&self.quicksave_path(), state)
    }
}

/// In-memory storage backend for deterministic tests or ephemeral sessions.
#[derive(Debug, Default, Clone)]
pub struct MemoryStorage {
    ledger: LedgerStore,
    quicksave: Option<MatchState>,
}

impl StorageBackend for MemoryStorage {
    fn load_ledger(&self) -> Result<LedgerStore, StorageError> {
        Ok(self.ledger.clone())
    }

    fn save_ledger(&mut self, ledger: &LedgerStore) -> Result<(), StorageError> {
        self.ledger = ledger.clone();
        Ok(())
    }

    fn load_quicksave(&self) -> Result<Option<MatchState>, StorageError> {
        Ok(self.quicksave.clone())
    }

    fn save_quicksave(&mut self, state: &MatchState) -> Result<(), StorageError> {
        self.quicksave = Some(state.clone());
        Ok(())
    }
}

pub fn resolve_data_dir(xdg_data_home: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
    if let Some(xdg) = xdg_data_home.filter(|s| !s.trim().is_empty()) {
        return Some(PathBuf::from(xdg).join("lobo"));
    }
    home.filter(|s| !s.trim().is_empty())
        .map(|h| PathBuf::from(h).join(".local/share/lobo"))
}

pub fn default_data_dir() -> Option<PathBuf> {
    let xdg = std::env::var("XDG_DATA_HOME").ok();
    let home = std::env::var("HOME").ok();
    resolve_data_dir(xdg.as_deref(), home.as_deref())
}

#[cfg(not(target_family = "wasm"))]
pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(target_family = "wasm")]
pub fn now_unix_secs() -> u64 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    {
        (js_sys::Date::now() / 1000.0).max(0.0) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::GameConfig;

    fn finished_match() -> MatchState {
        let mut state = MatchState::new_with_config(GameConfig::new(Difficulty::Easy, 40, 55));
        while state.match_status() == MatchStatus::InProgress {
            if state.round_status() == crate::engine::RoundStatus::InProgress {
                state.fold().unwrap();
            } else {
                state.start_next_round().unwrap();
            }
        }
        state
    }

    #[test]
    fn resolve_data_dir_prefers_xdg_data_home_then_home() {
        assert_eq!(
            resolve_data_dir(Some("/custom/data"), Some("/home/alice")),
            Some(PathBuf::from("/custom/data/lobo"))
        );
        assert_eq!(
            resolve_data_dir(Some("   "), Some("/home/alice")),
            Some(PathBuf::from("/home/alice/.local/share/lobo"))
        );
        assert_eq!(
            resolve_data_dir(None, Some("/home/alice")),
            Some(PathBuf::from("/home/alice/.local/share/lobo"))
        );
        assert_eq!(resolve_data_dir(None, None), None);
    }

    #[test]
    fn file_storage_roundtrips_ledger_and_quicksave() {
        let dir = std::env::temp_dir().join("lobo_storage_roundtrip_test");
        let _ = fs::remove_dir_all(&dir);

        let mut storage = FileStorage::new(dir.clone());
        assert_eq!(storage.load_ledger().unwrap(), LedgerStore::default());
        assert_eq!(storage.load_quicksave().unwrap(), None);

        let state = MatchState::new_with_config(GameConfig::new(Difficulty::Normal, 85, 9999));
        storage.save_quicksave(&state).unwrap();
        assert_eq!(storage.load_quicksave().unwrap(), Some(state));

        let mut ledger = LedgerStore::default();
        let done = finished_match();
        assert!(ledger.record_match(&done, 1_700_000_123));
        assert_eq!(ledger.recent_matches[0].difficulty, Difficulty::Easy);
        assert_eq!(ledger.recent_matches[0].target_score, 40);
        assert_eq!(ledger.recent_matches[0].seed, 55);

        storage.save_ledger(&ledger).unwrap();
        assert_eq!(storage.load_ledger().unwrap(), ledger);
        let _ = fs::remove_dir_all(&dir);
    }
}
