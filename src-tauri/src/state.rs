use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use crate::config::{ConfigFile, StatsFile};

pub struct AppState {
    pub config_path: PathBuf,
    pub config: Mutex<ConfigFile>,
    pub stats_path: PathBuf,
    pub stats: Mutex<StatsFile>,
    pub active_hotkey: Mutex<Option<String>>,
    pub hotkey_warning: Mutex<Option<String>>,
    pub cancels: Mutex<HashMap<String, Arc<AtomicBool>>>,
    pub http: reqwest::Client,
    pub icon_cache_dir: PathBuf,
    pub downloads_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub icon_memory: Mutex<HashMap<String, (u64, String)>>,
}
