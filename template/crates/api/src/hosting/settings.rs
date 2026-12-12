//! Configuration from environment variables: the ONLY place that reads them (clippy.toml bans
//! `std::env::var` elsewhere). Validated at startup: a missing/invalid value stops the process.

use std::str::FromStr;
use std::time::Duration;

use infrastructure::outbox::OutboxOptions;

use super::jwt::JwtOptions;

const DEFAULT_PORT: u16 = 8080;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// `PORT` (default 8080).
    pub port: u16,
    /// `DATABASE_URL`, e.g. `postgres://user:password@host:5432/db` (required).
    pub database_url: String,
    /// `AUTH_AUTHORITY` + `AUTH_AUDIENCE`.
    pub jwt: JwtOptions,
    /// `OUTBOX_ENABLED`, `OUTBOX_POLL_INTERVAL_MS`, `OUTBOX_BATCH_SIZE`, `OUTBOX_MAX_ATTEMPTS`.
    pub outbox: OutboxOptions,
    /// `OTEL_EXPORTER_OTLP_ENDPOINT`: traces are exported only when set.
    pub otlp_endpoint: Option<String>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SettingsError {
    #[error("environment variable {0} is required")]
    Missing(&'static str),
    #[error("environment variable {name} has an invalid value '{value}'")]
    Invalid { name: &'static str, value: String },
}

impl Settings {
    #[expect(
        clippy::disallowed_methods,
        reason = "the single place that reads environment variables"
    )]
    pub fn from_env() -> Result<Self, SettingsError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, SettingsError> {
        let get = |name: &str| lookup(name).filter(|value| !value.trim().is_empty());
        let defaults = OutboxOptions::default();
        Ok(Self {
            port: parse(&get, "PORT", DEFAULT_PORT, |_| true)?,
            database_url: get("DATABASE_URL").ok_or(SettingsError::Missing("DATABASE_URL"))?,
            jwt: JwtOptions {
                authority: get("AUTH_AUTHORITY"),
                audience: get("AUTH_AUDIENCE"),
            },
            outbox: OutboxOptions {
                enabled: parse(&get, "OUTBOX_ENABLED", defaults.enabled, |_| true)?,
                poll_interval: Duration::from_millis(parse(
                    &get,
                    "OUTBOX_POLL_INTERVAL_MS",
                    2000,
                    |ms| *ms >= 100,
                )?),
                batch_size: parse(&get, "OUTBOX_BATCH_SIZE", defaults.batch_size, |size| {
                    (1..=1000).contains(size)
                })?,
                max_attempts: parse(
                    &get,
                    "OUTBOX_MAX_ATTEMPTS",
                    defaults.max_attempts,
                    |attempts| (1..=100).contains(attempts),
                )?,
            },
            otlp_endpoint: get("OTEL_EXPORTER_OTLP_ENDPOINT"),
        })
    }
}

fn parse<T: FromStr>(
    get: &impl Fn(&str) -> Option<String>,
    name: &'static str,
    default: T,
    valid: impl Fn(&T) -> bool,
) -> Result<T, SettingsError> {
    let Some(raw) = get(name) else {
        return Ok(default);
    };
    match raw.trim().parse::<T>() {
        Ok(value) if valid(&value) => Ok(value),
        _ => Err(SettingsError::Invalid { name, value: raw }),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn settings(pairs: &[(&str, &str)]) -> Result<Settings, SettingsError> {
        let values: HashMap<String, String> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        Settings::from_lookup(|name| values.get(name).cloned())
    }

    #[test]
    fn defaults_apply_when_only_the_database_is_set() {
        let settings = settings(&[("DATABASE_URL", "postgres://db")]).unwrap();

        assert_eq!(settings.port, DEFAULT_PORT);
        assert_eq!(settings.outbox, OutboxOptions::default());
        assert_eq!(settings.jwt, JwtOptions::default());
        assert_eq!(settings.otlp_endpoint, None);
    }

    #[test]
    fn reads_every_variable() {
        let settings = settings(&[
            ("DATABASE_URL", "postgres://db"),
            ("PORT", "5099"),
            ("AUTH_AUTHORITY", "https://idp"),
            ("AUTH_AUDIENCE", "svc"),
            ("OUTBOX_ENABLED", "false"),
            ("OUTBOX_POLL_INTERVAL_MS", "500"),
            ("OUTBOX_BATCH_SIZE", "10"),
            ("OUTBOX_MAX_ATTEMPTS", "3"),
            ("OTEL_EXPORTER_OTLP_ENDPOINT", "http://collector:4318"),
        ])
        .unwrap();

        assert_eq!(settings.port, 5099);
        assert_eq!(settings.jwt.authority.as_deref(), Some("https://idp"));
        assert!(!settings.outbox.enabled);
        assert_eq!(settings.outbox.poll_interval, Duration::from_millis(500));
        assert_eq!(settings.outbox.batch_size, 10);
        assert_eq!(settings.outbox.max_attempts, 3);
        assert!(settings.otlp_endpoint.is_some());
    }

    #[test]
    fn missing_database_and_invalid_values_fail_fast() {
        assert_eq!(settings(&[]), Err(SettingsError::Missing("DATABASE_URL")));
        assert!(matches!(
            settings(&[("DATABASE_URL", "x"), ("PORT", "http")]),
            Err(SettingsError::Invalid { name: "PORT", .. })
        ));
        assert!(matches!(
            settings(&[("DATABASE_URL", "x"), ("OUTBOX_BATCH_SIZE", "0")]),
            Err(SettingsError::Invalid {
                name: "OUTBOX_BATCH_SIZE",
                ..
            })
        ));
    }
}
