use std::time::Duration;

use serde::{Deserialize, de::DeserializeOwned};
use time::OffsetDateTime;
use ureq::{
    Agent,
    tls::{RootCerts, TlsConfig, TlsProvider},
};

pub(crate) type Failure = Box<dyn std::error::Error + Send + Sync>;
pub(crate) const CLOCK_TOLERANCE: time::Duration = time::Duration::minutes(5);
const PATCH_URL: &str = "https://hsreplay.net/api/v1/battlegrounds/meta_periods/live/";

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub(crate) struct LivePatch {
    pub(crate) period_start: i64,
    pub(crate) patch_version: String,
}

impl LivePatch {
    pub(crate) fn fetch(agent: &Agent) -> Result<Self, Failure> {
        let patch: Self = get_json(agent, PATCH_URL)?;
        patch.start(OffsetDateTime::now_utc())?;
        Ok(patch)
    }

    pub(crate) fn start(&self, now: OffsetDateTime) -> Result<OffsetDateTime, Failure> {
        let start =
            OffsetDateTime::from_unix_timestamp_nanos(i128::from(self.period_start) * 1_000_000)?;
        if self.patch_version.trim().is_empty() || start > now + CLOCK_TOLERANCE {
            return Err("Invalid live Battlegrounds patch".into());
        }
        Ok(start)
    }

    pub(crate) fn includes(&self, at: OffsetDateTime, now: OffsetDateTime) -> bool {
        self.start(now)
            .is_ok_and(|start| at >= start && at <= now + CLOCK_TOLERANCE)
    }
}

pub(crate) fn get_json<T: DeserializeOwned>(agent: &Agent, url: &str) -> Result<T, Failure> {
    Ok(agent
        .get(url)
        .header("Accept", "application/json")
        .call()?
        .body_mut()
        .with_config()
        .limit(8 * 1024 * 1024)
        .read_json()?)
}

pub(crate) struct Refresh<T> {
    pub(crate) patch: Option<LivePatch>,
    pub(crate) data: Result<T, Failure>,
}

pub(crate) fn refresh_for_patch<T>(
    agent: &Agent,
    load: impl FnOnce(&LivePatch) -> Result<T, Failure>,
) -> Refresh<T> {
    match LivePatch::fetch(agent) {
        Ok(patch) => {
            let data = load(&patch);
            Refresh {
                patch: Some(patch),
                data,
            }
        }
        Err(error) => Refresh {
            patch: None,
            data: Err(error),
        },
    }
}

pub(crate) fn agent() -> Agent {
    agent_with_timeout(Duration::from_secs(10))
}

pub(crate) fn agent_with_timeout(timeout: Duration) -> Agent {
    Agent::config_builder()
        .timeout_global(Some(timeout))
        .https_only(true)
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
}
