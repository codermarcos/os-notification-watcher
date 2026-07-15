use anyhow::{Context, Result};
use regex::Regex;

use crate::config::{Filters, MatchMode};
use crate::notification::Notification;

pub struct Matcher {
    app_name: Option<Regex>,
    message: Option<Regex>,
    mode: MatchMode,
}

impl Matcher {
    pub fn from_filters(filters: &Filters) -> Result<Self> {
        let app_name = compile_optional(filters.app_name.as_deref(), "app_name")?;
        let message = compile_optional(filters.message.as_deref(), "message")?;
        Ok(Self {
            app_name,
            message,
            mode: filters.match_mode,
        })
    }

    pub fn matches(&self, notification: &Notification) -> bool {
        let mut results = Vec::new();

        if let Some(pattern) = &self.app_name {
            results.push(pattern.is_match(&notification.app_name));
        }

        if let Some(pattern) = &self.message {
            let haystack = format!("{}\n{}", notification.summary, notification.body);
            results.push(pattern.is_match(&haystack));
        }

        if results.is_empty() {
            return true;
        }

        match self.mode {
            MatchMode::Any => results.iter().any(|&matched| matched),
            MatchMode::All => results.iter().all(|&matched| matched),
        }
    }
}

fn compile_optional(pattern: Option<&str>, field: &str) -> Result<Option<Regex>> {
    pattern
        .map(|value| {
            Regex::new(value).with_context(|| format!("compiling {field} regex '{value}'"))
        })
        .transpose()
}
