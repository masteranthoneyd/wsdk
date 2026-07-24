use std::fs::File;
use std::path::Path;
use std::time::Duration;

use reqwest::blocking::Client;
use reqwest::redirect::{Attempt, Policy};
use url::Url;

use crate::application::Downloader;
use crate::error::WsdkError;

pub struct HttpDownloader {
    client: Client,
}

impl HttpDownloader {
    pub fn new() -> Result<Self, WsdkError> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(30))
            .timeout(Duration::from_secs(30 * 60))
            .redirect(Policy::custom(https_redirect))
            .build()
            .map_err(|error| WsdkError::Download(format!("Cannot create HTTP client: {error}")))?;
        Ok(Self { client })
    }
}

impl Downloader for HttpDownloader {
    fn download(&self, url: &str, destination: &Path) -> Result<(), WsdkError> {
        let url = Url::parse(url)
            .map_err(|_| WsdkError::Download("Download URL is invalid".to_owned()))?;
        if url.scheme() != "https" {
            return Err(WsdkError::Download(
                "Download URL must use HTTPS".to_owned(),
            ));
        }
        let mut response = self
            .client
            .get(url)
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .map_err(redacted_download_error)?;
        if response.url().scheme() != "https" {
            return Err(WsdkError::Download(
                "Download redirect resolved to a non-HTTPS URL".to_owned(),
            ));
        }
        let expected = response.content_length();
        let mut output = File::create(destination)
            .map_err(|error| WsdkError::Access(format!("Cannot create download file: {error}")))?;
        let actual = std::io::copy(&mut response, &mut output).map_err(|error| {
            WsdkError::Download(format!("JDK download was interrupted: {error}"))
        })?;
        output
            .sync_all()
            .map_err(|error| WsdkError::Access(format!("Cannot flush download file: {error}")))?;
        if expected.is_some_and(|expected| expected != actual) {
            return Err(WsdkError::Download(format!(
                "Downloaded archive length mismatch: expected {}, received {actual}",
                expected.unwrap_or_default()
            )));
        }
        Ok(())
    }
}

fn redacted_download_error(error: reqwest::Error) -> WsdkError {
    match error.status() {
        Some(status) => WsdkError::Download(format!("JDK download failed with HTTP {status}")),
        None if error.is_timeout() => WsdkError::Download("JDK download timed out".to_owned()),
        None => WsdkError::Download(
            "JDK download failed because of a network, proxy, or TLS error".to_owned(),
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
