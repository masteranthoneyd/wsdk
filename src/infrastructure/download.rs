use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use reqwest::blocking::Client;
use reqwest::redirect::{Attempt, Policy};
use url::Url;

use crate::application::{DownloadProgress, Downloader};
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
    fn download(
        &self,
        url: &str,
        destination: &Path,
        progress: &dyn DownloadProgress,
    ) -> Result<(), WsdkError> {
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
        progress.started(expected);
        let mut output = File::create(destination)
            .map_err(|error| WsdkError::Access(format!("Cannot create download file: {error}")))?;
        let actual = copy_with_progress(&mut response, &mut output, expected, progress)
            .map_err(copy_error)?;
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

#[derive(Debug)]
enum CopyError {
    Read(std::io::Error),
    Write(std::io::Error),
}

fn copy_error(error: CopyError) -> WsdkError {
    match error {
        CopyError::Read(error) => {
            WsdkError::Download(format!("JDK download was interrupted: {error}"))
        }
        CopyError::Write(error) => {
            WsdkError::Access(format!("Cannot write download file: {error}"))
        }
    }
}

fn copy_with_progress<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    total: Option<u64>,
    progress: &dyn DownloadProgress,
) -> Result<u64, CopyError> {
    let mut buffer = [0_u8; 64 * 1024];
    let mut downloaded = 0_u64;
    loop {
        let read = reader.read(&mut buffer).map_err(CopyError::Read)?;
        if read == 0 {
            return Ok(downloaded);
        }
        writer
            .write_all(&buffer[..read])
            .map_err(CopyError::Write)?;
        downloaded += read as u64;
        progress.advanced(downloaded, total);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io::{self, Cursor, Read, Write};

    use crate::application::DownloadProgress;
    use crate::error::WsdkError;

    use super::{CopyError, copy_error, copy_with_progress};

    struct FailingReader;

    impl Read for FailingReader {
        fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("reader failed"))
        }
    }

    struct FailingWriter;

    impl Write for FailingWriter {
        fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("writer failed"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[derive(Default)]
    struct RecordingProgress {
        updates: RefCell<Vec<(u64, Option<u64>)>>,
    }

    impl DownloadProgress for RecordingProgress {
        fn started(&self, _total: Option<u64>) {}

        fn advanced(&self, downloaded: u64, total: Option<u64>) {
            self.updates.borrow_mut().push((downloaded, total));
        }
    }

    #[test]
    fn copy_reports_cumulative_bytes_with_known_total_for_each_chunk() {
        let input = vec![7_u8; 2 * 64 * 1024 + 10];
        let mut reader = Cursor::new(input.clone());
        let mut output = Vec::new();
        let progress = RecordingProgress::default();

        let copied = copy_with_progress(
            &mut reader,
            &mut output,
            Some(input.len() as u64),
            &progress,
        )
        .unwrap();

        assert_eq!(copied, input.len() as u64);
        assert_eq!(output, input);
        assert_eq!(
            *progress.updates.borrow(),
            vec![
                (64 * 1024, Some(input.len() as u64)),
                (2 * 64 * 1024, Some(input.len() as u64)),
                (input.len() as u64, Some(input.len() as u64))
            ]
        );
    }

    #[test]
    fn copy_reports_cumulative_bytes_without_total_for_each_chunk() {
        let input = vec![3_u8; 64 * 1024 + 9];
        let mut reader = Cursor::new(input.clone());
        let mut output = Vec::new();
        let progress = RecordingProgress::default();

        let copied = copy_with_progress(&mut reader, &mut output, None, &progress).unwrap();

        assert_eq!(copied, input.len() as u64);
        assert_eq!(output, input);
        assert_eq!(
            *progress.updates.borrow(),
            vec![(64 * 1024, None), (input.len() as u64, None)]
        );
    }

    #[test]
    fn copy_preserves_reader_error_source() {
        let progress = RecordingProgress::default();

        let error =
            copy_with_progress(&mut FailingReader, &mut Vec::new(), None, &progress).unwrap_err();

        assert!(matches!(error, CopyError::Read(_)));
        assert!(matches!(copy_error(error), WsdkError::Download(_)));
        assert!(progress.updates.borrow().is_empty());
    }

    #[test]
    fn copy_preserves_writer_error_source_without_reporting_progress() {
        let progress = RecordingProgress::default();

        let error = copy_with_progress(
            &mut Cursor::new(vec![1_u8]),
            &mut FailingWriter,
            Some(1),
            &progress,
        )
        .unwrap_err();

        assert!(matches!(error, CopyError::Write(_)));
        assert!(matches!(copy_error(error), WsdkError::Access(_)));
        assert!(progress.updates.borrow().is_empty());
    }
}
