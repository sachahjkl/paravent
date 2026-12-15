use crate::paths::state_dir;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io;

#[derive(Clone, Default)]
pub(super) struct Choices {
    pub account: String,
    pub sessions: BTreeMap<String, String>,
}

impl Choices {
    pub fn load(first_account: &str) -> Self {
        let directory = state_dir();
        match fs::read(directory.join("greeter.json")) {
            Ok(data) => {
                let value: Value = serde_json::from_slice(&data).unwrap_or_default();
                Self {
                    account: value["account"].as_str().unwrap_or_default().into(),
                    sessions: serde_json::from_value(value["sessions"].clone()).unwrap_or_default(),
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let mut choices = Self::default();
                // Remove after the first release with account selection. The old file had no
                // account name, so assign its session to the first configured account.
                if let Ok(session) = fs::read_to_string(directory.join("last-session")) {
                    choices
                        .sessions
                        .insert(first_account.into(), session.trim().into());
                    let _ = choices.save();
                }
                choices
            }
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> io::Result<()> {
        let directory = state_dir();
        fs::create_dir_all(&directory)?;
        let file = directory.join("greeter.json");
        let temporary = file.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(
            &temporary,
            json!({"account": self.account, "sessions": self.sessions}).to_string(),
        )?;
        fs::rename(temporary, file)
    }
}
