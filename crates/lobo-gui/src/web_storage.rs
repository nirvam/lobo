use std::fmt;

use lobo_core::engine::MatchState;
use lobo_core::ledger::{LedgerStore, StorageBackend, StorageError};

pub const LEDGER_STORAGE_KEY: &str = "lobo.ledger.v1";
pub const QUICKSAVE_STORAGE_KEY: &str = "lobo.quicksave.v1";

pub trait KeyValueStore: fmt::Debug {
    fn get_item(&self, key: &str) -> Result<Option<String>, String>;
    fn set_item(&mut self, key: &str, value: &str) -> Result<(), String>;
}

#[derive(Debug)]
pub struct KvStorageBackend<K: KeyValueStore> {
    store: K,
}

impl<K: KeyValueStore> KvStorageBackend<K> {
    pub const fn new(store: K) -> Self {
        Self { store }
    }
}

impl<K: KeyValueStore> StorageBackend for KvStorageBackend<K> {
    fn load_ledger(&self) -> Result<LedgerStore, StorageError> {
        match self.store.get_item(LEDGER_STORAGE_KEY) {
            Ok(Some(raw)) => Ok(serde_json::from_str(&raw)?),
            Ok(None) => Ok(LedgerStore::default()),
            Err(err) => Err(StorageError::Backend(err)),
        }
    }

    fn save_ledger(&mut self, ledger: &LedgerStore) -> Result<(), StorageError> {
        let payload = serde_json::to_string(ledger)?;
        self.store
            .set_item(LEDGER_STORAGE_KEY, &payload)
            .map_err(StorageError::Backend)
    }

    fn load_quicksave(&self) -> Result<Option<MatchState>, StorageError> {
        match self.store.get_item(QUICKSAVE_STORAGE_KEY) {
            Ok(Some(raw)) => Ok(Some(serde_json::from_str(&raw)?)),
            Ok(None) => Ok(None),
            Err(err) => Err(StorageError::Backend(err)),
        }
    }

    fn save_quicksave(&mut self, state: &MatchState) -> Result<(), StorageError> {
        let payload = serde_json::to_string(state)?;
        self.store
            .set_item(QUICKSAVE_STORAGE_KEY, &payload)
            .map_err(StorageError::Backend)
    }
}

#[cfg(target_family = "wasm")]
#[derive(Debug, Default)]
pub struct BrowserLocalStorage;

#[cfg(target_family = "wasm")]
impl BrowserLocalStorage {
    fn storage() -> Result<web_sys::Storage, String> {
        let window = web_sys::window().ok_or_else(|| "missing browser window".to_string())?;
        window
            .local_storage()
            .map_err(|err| format!("localStorage access denied: {err:?}"))?
            .ok_or_else(|| "localStorage unavailable".to_string())
    }
}

#[cfg(target_family = "wasm")]
impl KeyValueStore for BrowserLocalStorage {
    fn get_item(&self, key: &str) -> Result<Option<String>, String> {
        Self::storage()?
            .get_item(key)
            .map_err(|err| format!("localStorage get_item failed: {err:?}"))
    }

    fn set_item(&mut self, key: &str, value: &str) -> Result<(), String> {
        Self::storage()?
            .set_item(key, value)
            .map_err(|err| format!("localStorage set_item failed: {err:?}"))
    }
}

#[cfg(target_family = "wasm")]
pub fn default_web_storage() -> Box<dyn StorageBackend> {
    Box::new(KvStorageBackend::new(BrowserLocalStorage))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use lobo_core::card::Difficulty;
    use lobo_core::engine::GameConfig;

    use super::*;

    #[derive(Debug, Default)]
    struct FakeLocalStorage {
        map: HashMap<String, String>,
    }

    impl KeyValueStore for FakeLocalStorage {
        fn get_item(&self, key: &str) -> Result<Option<String>, String> {
            Ok(self.map.get(key).cloned())
        }

        fn set_item(&mut self, key: &str, value: &str) -> Result<(), String> {
            self.map.insert(key.to_string(), value.to_string());
            Ok(())
        }
    }

    #[test]
    fn kv_storage_backend_roundtrips_ledger_and_quicksave() {
        let mut backend = KvStorageBackend::new(FakeLocalStorage::default());
        assert_eq!(backend.load_ledger().unwrap(), LedgerStore::default());
        assert_eq!(backend.load_quicksave().unwrap(), None);

        let state = MatchState::new_with_config(GameConfig::new(Difficulty::Normal, 75, 2026));
        backend.save_quicksave(&state).unwrap();
        assert_eq!(backend.load_quicksave().unwrap(), Some(state));

        let ledger = LedgerStore {
            matches_played: 3,
            matches_won: 2,
            ..Default::default()
        };
        backend.save_ledger(&ledger).unwrap();
        assert_eq!(backend.load_ledger().unwrap(), ledger);
    }
}
