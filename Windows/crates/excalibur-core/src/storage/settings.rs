//! Load and save `BrowserConfig` in the `settings` key/value table.

use rusqlite::params;

use super::Storage;
use crate::BrowserConfig;

/// Default `home_url` before it became DuckDuckGo. Every settings save stores all keys, so
/// older profiles can hold it without the user having chosen it.
const OLD_DEFAULT_HOME_URL: &str = "https://example.com";

impl Storage {
    /// Loads persisted settings overlaid on `defaults`.
    pub fn load_settings(&self, defaults: &BrowserConfig) -> Result<BrowserConfig, String> {
        let mut cfg = defaults.clone();
        let mut stmt = self
            .conn
            .prepare("SELECT key, value FROM settings")
            .map_err(|e| format!("Failed to query settings: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|e| format!("Failed to map settings: {e}"))?;

        for item in rows {
            let (key, value) = item.map_err(|e| format!("Failed to read setting row: {e}"))?;
            match key.as_str() {
                "home_url" if !value.trim().is_empty() && value != OLD_DEFAULT_HOME_URL => {
                    cfg.home_url = value;
                }
                "search_template" if value.contains("{query}") => cfg.search_template = value,
                "renderer_process_limit" => {
                    if let Ok(limit) = value.parse::<u32>() {
                        cfg.renderer_process_limit = limit.clamp(1, 32);
                    }
                }
                "tab_sleep_timeout_secs" => {
                    if let Ok(secs) = value.parse::<u64>() {
                        cfg.tab_sleep_timeout_secs = secs.max(30);
                    }
                }
                "ad_block_enabled" => {
                    cfg.ad_block_enabled = value != "false";
                }
                "low_end_mode" => {
                    cfg.low_end_mode = value != "false";
                }
                "keep_signed_in" => {
                    cfg.keep_signed_in = value == "true";
                }
                _ => {}
            }
        }
        Ok(cfg)
    }

    /// Persists `config` fields into the settings table.
    pub fn save_settings(&self, config: &BrowserConfig) -> Result<(), String> {
        let pairs = [
            ("home_url", config.home_url.as_str()),
            ("search_template", config.search_template.as_str()),
            (
                "renderer_process_limit",
                &config.renderer_process_limit.to_string(),
            ),
            (
                "tab_sleep_timeout_secs",
                &config.tab_sleep_timeout_secs.to_string(),
            ),
            (
                "ad_block_enabled",
                if config.ad_block_enabled {
                    "true"
                } else {
                    "false"
                },
            ),
            (
                "low_end_mode",
                if config.low_end_mode { "true" } else { "false" },
            ),
            (
                "keep_signed_in",
                if config.keep_signed_in {
                    "true"
                } else {
                    "false"
                },
            ),
        ];
        for (key, value) in pairs {
            self.conn
                .execute(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![key, value],
                )
                .map_err(|e| format!("Failed to save setting {key}: {e}"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::storage::Storage;
    use crate::BrowserConfig;

    #[test]
    fn settings_round_trip_and_clamping() {
        let store = Storage::open_in_memory().expect("in-memory db");
        let cfg = BrowserConfig {
            home_url: "https://rust-lang.org".to_owned(),
            search_template: "https://kagi.com/search?q={query}".to_owned(),
            renderer_process_limit: 6,
            tab_sleep_timeout_secs: 300,
            ad_block_enabled: false,
            low_end_mode: false,
            keep_signed_in: true,
        };
        store.save_settings(&cfg).expect("save settings");

        let loaded = store
            .load_settings(&BrowserConfig::default())
            .expect("load settings");
        assert_eq!(loaded.home_url, "https://rust-lang.org");
        assert_eq!(loaded.search_template, "https://kagi.com/search?q={query}");
        assert_eq!(loaded.renderer_process_limit, 6);
        assert_eq!(loaded.tab_sleep_timeout_secs, 300);
        assert!(!loaded.ad_block_enabled);
        assert!(!loaded.low_end_mode);
        assert!(loaded.keep_signed_in);
    }

    #[test]
    fn keep_signed_in_defaults_false_and_round_trips() {
        let store = Storage::open_in_memory().expect("in-memory db");
        let initial = store
            .load_settings(&BrowserConfig::default())
            .expect("load defaults");
        assert!(!initial.keep_signed_in);

        let enabled = BrowserConfig {
            keep_signed_in: true,
            ..Default::default()
        };
        store.save_settings(&enabled).expect("save enabled");
        let loaded_on = store
            .load_settings(&BrowserConfig::default())
            .expect("load enabled");
        assert!(loaded_on.keep_signed_in);

        let disabled = BrowserConfig {
            keep_signed_in: false,
            ..Default::default()
        };
        store.save_settings(&disabled).expect("save disabled");
        let loaded_off = store
            .load_settings(&BrowserConfig::default())
            .expect("load disabled");
        assert!(!loaded_off.keep_signed_in);
    }

    #[test]
    fn saved_old_default_home_url_uses_new_default() {
        let store = Storage::open_in_memory().expect("in-memory db");
        let cfg = BrowserConfig {
            home_url: "https://example.com".to_owned(),
            ..Default::default()
        };
        store.save_settings(&cfg).expect("save settings");

        let loaded = store
            .load_settings(&BrowserConfig::default())
            .expect("load settings");
        assert_eq!(loaded.home_url, "https://duckduckgo.com/");
    }
}
