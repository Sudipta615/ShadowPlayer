//! Key/value settings repository.

use crate::db::Database;
use domain::models::AppSettings;
use rusqlite::{params, OptionalExtension, Result};

pub struct SettingsRepo {
    db: Database,
}

impl SettingsRepo {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    pub fn load(&self) -> Result<AppSettings> {
        let json: Option<String> = self.db.with_read_conn(|conn| {
            let json: Option<String> = conn
                .query_row(
                    "SELECT value FROM settings WHERE key = 'app_settings';",
                    [],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(json)
        })?;

        match json {
            Some(s) => match serde_json::from_str(&s) {
                Ok(settings) => Ok(settings),
                Err(e) => {
                    // Do not fail the launch over unreadable settings, but
                    // make the loss visible *and recoverable*: `save`
                    // would otherwise overwrite the corrupt blob with
                    // defaults on the next settings change, destroying a
                    // payload that may only be one field away from
                    // loading. Preserve the raw text under a timestamped
                    // key first. `AppSettings` carries
                    // `#[serde(default)]`, so a payload written by an
                    // older build with fewer fields still loads above.
                    let ts = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let backup_key = format!("app_settings_corrupt_{ts}");
                    let preserved = self.db.with_conn(|conn| {
                        conn.execute(
                            "INSERT INTO settings (key, value) VALUES (?1, ?2)
                             ON CONFLICT(key) DO NOTHING;",
                            params![backup_key, s],
                        )?;
                        Ok(())
                    });
                    match preserved {
                        Ok(()) => log::warn!(
                            "Ignoring unreadable app settings, using defaults ({e}); \
                             the original payload was preserved under {backup_key}"
                        ),
                        Err(be) => log::warn!(
                            "Ignoring unreadable app settings, using defaults ({e}); \
                             could not preserve the original payload: {be}"
                        ),
                    }
                    Ok(AppSettings::default())
                }
            },
            None => Ok(AppSettings::default()),
        }
    }

    pub fn save(&self, settings: &AppSettings) -> Result<()> {
        // `unwrap_or_default()` here used to write an *empty string* when
        // serialization failed, which the next load then treated as "no
        // settings" — silently wiping the user's configuration.
        let json = serde_json::to_string(settings).map_err(|e| {
            rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("could not serialize app settings: {e}"),
            )))
        })?;
        self.set_value("app_settings", &json)
    }

    /// Commit a complete profile together. Serialize before entering the writer lock.
    pub fn save_batch(&self, values: &[(&str, String)]) -> Result<()> {
        self.save_profile(values, &[])
    }

    /// Merge named EQ curves in the same transaction as profile activation.
    /// Preserve local IDs, existing device bindings and the user's default.
    pub fn save_profile(
        &self,
        values: &[(&str, String)],
        curves: &[(String, String, bool)],
    ) -> Result<()> {
        self.db.with_write_conn(|conn| {
            let tx = conn.transaction()?;
            {
                let mut upsert = tx.prepare_cached(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value;",
                )?;
                for (key, value) in values {
                    upsert.execute(params![key, value])?;
                }
            }
            if !curves.is_empty(){
                let mut insert=tx.prepare_cached("INSERT INTO eq_presets
                    (id,name,source,curve_json,output_pattern,is_default,created_at,updated_at)
                    SELECT ?1,?2,?3,?4,NULL,?5 AND NOT EXISTS(SELECT 1 FROM eq_presets WHERE is_default=1),
                        unixepoch(),unixepoch()
                    WHERE NOT EXISTS(SELECT 1 FROM eq_presets WHERE name=?2 AND curve_json=?4)")?;
                for (name,curve,default) in curves{
                    insert.execute(params![uuid::Uuid::new_v4().to_string(),name,crate::SOURCE_USER,curve,default])?;
                }
            }
            tx.commit()
        })
    }

    pub fn get_value(&self, key: &str) -> Result<Option<String>> {
        self.db.with_read_conn(|conn| {
            let val: Option<String> = conn
                .query_row(
                    "SELECT value FROM settings WHERE key = ?1;",
                    params![key],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(val)
        })
    }

    pub fn set_value(&self, key: &str, value: &str) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value;",
                params![key, value],
            )?;
            Ok(())
        })
    }
}
