use std::io::Read;
use std::time::Duration;

use reqwest::blocking::Client;
use reqwest::redirect::{Attempt, Policy};
use url::Url;

use crate::error::WsdkError;

const MAX_METADATA_BYTES: u64 = 64 * 1024 * 1024;

pub trait FeedFetcher {
    fn fetch(&self) -> Result<Vec<u8>, WsdkError>;
}

pub struct HttpFeedFetcher {
    url: Url,
    client: Client,
}

impl HttpFeedFetcher {
    pub fn new(url: &str) -> Result<Self, WsdkError> {
        let url = Url::parse(url)
            .map_err(|_| WsdkError::Metadata("Metadata URL is invalid".to_owned()))?;
        if url.scheme() != "https" {
            return Err(WsdkError::Metadata(
                "Metadata URL must use HTTPS".to_owned(),
            ));
        }
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(60))
            .redirect(Policy::custom(https_redirect))
            .build()
            .map_err(|error| WsdkError::Metadata(format!("Cannot create HTTP client: {error}")))?;
        Ok(Self { url, client })
    }
}

impl FeedFetcher for HttpFeedFetcher {
    fn fetch(&self) -> Result<Vec<u8>, WsdkError> {
        let response = self
            .client
            .get(self.url.clone())
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .map_err(redacted_metadata_error)?;
        if response.url().scheme() != "https" {
            return Err(WsdkError::Metadata(
                "Metadata redirect resolved to a non-HTTPS URL".to_owned(),
            ));
        }
        if response
            .content_length()
            .is_some_and(|length| length > MAX_METADATA_BYTES)
        {
            return Err(WsdkError::Metadata(
                "Metadata response is too large".to_owned(),
            ));
        }
        let mut bytes = Vec::new();
        response
            .take(MAX_METADATA_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| {
                WsdkError::Metadata(format!("Metadata response was interrupted: {error}"))
            })?;
        if bytes.len() as u64 > MAX_METADATA_BYTES {
            return Err(WsdkError::Metadata(
                "Metadata response is too large".to_owned(),
            ));
        }
        Ok(bytes)
    }
}

fn redacted_metadata_error(error: reqwest::Error) -> WsdkError {
    match error.status() {
        Some(status) => WsdkError::Metadata(format!("Metadata request failed with HTTP {status}")),
        None if error.is_timeout() => WsdkError::Metadata("Metadata request timed out".to_owned()),
        None => WsdkError::Metadata(
            "Metadata request failed because of a network, proxy, or TLS error".to_owned(),
        ),
    }
}

fn https_redirect(attempt: Attempt<'_>) -> reqwest::redirect::Action {
    if attempt.previous().len() >= 10 {
        attempt.error("too many redirects")
    } else if attempt.url().scheme() != "https" {
        attempt.error("redirect to non-HTTPS URL refused")
    } else {
        attempt.follow()
    }
}
