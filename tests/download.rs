use tempfile::TempDir;
use wsdk::application::{Downloader, NoDownloadProgress};
use wsdk::infrastructure::HttpDownloader;

#[test]
fn download_errors_do_not_expose_signed_query_strings() {
    let temp = TempDir::new().unwrap();
    let destination = temp.path().join("archive.partial");
    let error = HttpDownloader::new()
        .unwrap()
        .download(
            "https://127.0.0.1:1/archive.zip?signature=top-secret-token",
            &destination,
            &NoDownloadProgress,
        )
        .unwrap_err();
    let message = error.to_string();
    assert!(!message.contains("top-secret-token"));
    assert!(!message.contains("signature="));
}
