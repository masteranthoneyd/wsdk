use std::cell::RefCell;
use std::io::Write;
use std::time::Duration;

use indicatif::{ProgressBar, ProgressDrawTarget, ProgressStyle};

use crate::application::{DownloadProgress, InstallProgress};

const KNOWN_TEMPLATE: &str =
    "Downloading [{bar:40}] {percent}% {bytes}/{total_bytes} {bytes_per_sec} ETA {eta}";
const UNKNOWN_TEMPLATE: &str = "{spinner} Downloading {bytes} {bytes_per_sec}";

pub(super) struct CliInstallProgress<'a> {
    selector: String,
    renderer: Renderer<'a>,
}

enum Renderer<'a> {
    Plain(RefCell<&'a mut dyn Write>),
    Interactive {
        active: RefCell<Option<ProgressBar>>,
        hidden: bool,
    },
}

impl<'a> CliInstallProgress<'a> {
    pub(super) fn plain(selector: &str, stderr: &'a mut dyn Write) -> Self {
        Self {
            selector: selector.to_owned(),
            renderer: Renderer::Plain(RefCell::new(stderr)),
        }
    }

    pub(super) fn interactive(selector: &str) -> Self {
        Self {
            selector: selector.to_owned(),
            renderer: Renderer::Interactive {
                active: RefCell::new(None),
                hidden: false,
            },
        }
    }

    #[cfg(test)]
    fn interactive_hidden(selector: &str) -> Self {
        Self {
            selector: selector.to_owned(),
            renderer: Renderer::Interactive {
                active: RefCell::new(None),
                hidden: true,
            },
        }
    }

    pub(super) fn resolving(&self) {
        self.phase(format_args!("Resolving {}...", self.selector));
    }

    pub(super) fn cached_metadata_notice(&self) {
        self.phase(format_args!(
            "Showing cached metadata (network unavailable)."
        ));
    }

    fn phase(&self, message: std::fmt::Arguments<'_>) {
        match &self.renderer {
            Renderer::Plain(writer) => {
                let _ = writeln!(writer.borrow_mut(), "{message}");
            }
            Renderer::Interactive { active, hidden } => {
                clear_active(active);
                let line = ProgressBar::with_draw_target(None, draw_target(*hidden));
                line.println(message.to_string());
                line.finish_and_clear();
            }
        }
    }
}

impl DownloadProgress for CliInstallProgress<'_> {
    fn advanced(&self, downloaded: u64, _total: Option<u64>) {
        if let Renderer::Interactive { active, .. } = &self.renderer
            && let Some(progress) = active.borrow().as_ref()
        {
            progress.set_position(downloaded);
        }
    }
}

impl InstallProgress for CliInstallProgress<'_> {
    fn download_started(&self, total: Option<u64>) {
        match &self.renderer {
            Renderer::Plain(writer) => {
                let _ = writeln!(writer.borrow_mut(), "Downloading {}...", self.selector);
            }
            Renderer::Interactive { active, hidden } => {
                clear_active(active);
                let progress = match total {
                    Some(total) => ProgressBar::new(total).with_style(known_style()),
                    None => {
                        let progress = ProgressBar::new_spinner().with_style(unknown_style());
                        progress.enable_steady_tick(Duration::from_millis(100));
                        progress
                    }
                };
                progress.set_draw_target(draw_target(*hidden));
                *active.borrow_mut() = Some(progress);
            }
        }
    }

    fn verifying(&self) {
        self.phase(format_args!("Verifying checksum..."));
    }

    fn extracting(&self) {
        self.phase(format_args!("Extracting..."));
    }

    fn completed(&self) {
        if let Renderer::Interactive { active, .. } = &self.renderer {
            clear_active(active);
        }
    }
}

impl Drop for CliInstallProgress<'_> {
    fn drop(&mut self) {
        if let Renderer::Interactive { active, .. } = &self.renderer {
            clear_active(active);
        }
    }
}

fn clear_active(active: &RefCell<Option<ProgressBar>>) {
    if let Some(progress) = active.borrow_mut().take() {
        progress.finish_and_clear();
    }
}

fn draw_target(hidden: bool) -> ProgressDrawTarget {
    if hidden {
        ProgressDrawTarget::hidden()
    } else {
        ProgressDrawTarget::stderr_with_hz(10)
    }
}

fn known_style() -> ProgressStyle {
    ProgressStyle::with_template(KNOWN_TEMPLATE)
        .expect("static progress template is valid")
        .progress_chars("##-")
}

fn unknown_style() -> ProgressStyle {
    ProgressStyle::with_template(UNKNOWN_TEMPLATE)
        .expect("static progress template is valid")
        .tick_chars("|/-\\ ")
}

#[cfg(test)]
mod tests {
    use std::io::{self, Write};

    use crate::application::{DownloadProgress, InstallProgress};

    use super::{CliInstallProgress, KNOWN_TEMPLATE, Renderer, UNKNOWN_TEMPLATE};

    fn render_plain(total: Option<u64>) -> Vec<u8> {
        let mut output = Vec::new();
        {
            let progress = CliInstallProgress::plain("temurin-21", &mut output);
            progress.resolving();
            progress.download_started(total);
            progress.advanced(512, total);
            progress.verifying();
            progress.extracting();
            progress.completed();
        }
        output
    }

    #[test]
    fn plain_renderer_writes_exact_stable_phase_lines() {
        let output = render_plain(Some(1024));

        assert_eq!(
            String::from_utf8(output.clone()).unwrap(),
            concat!(
                "Resolving temurin-21...\n",
                "Downloading temurin-21...\n",
                "Verifying checksum...\n",
                "Extracting...\n",
            )
        );
        assert!(!output.contains(&0x1b));
        assert!(!output.contains(&b'\r'));
    }

    #[test]
    fn plain_renderer_handles_unknown_size_without_dynamic_output() {
        assert_eq!(render_plain(None), render_plain(Some(1024)));
    }

    #[test]
    fn cached_metadata_notice_uses_the_injected_diagnostic_writer() {
        let mut stderr = Vec::new();
        {
            let progress = CliInstallProgress::plain("temurin-21", &mut stderr);
            progress.cached_metadata_notice();
        }

        assert_eq!(
            String::from_utf8(stderr).unwrap(),
            "Showing cached metadata (network unavailable).\n"
        );
    }

    struct FailingWriter;

    impl Write for FailingWriter {
        fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("render failed"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("render failed"))
        }
    }

    #[test]
    fn renderer_failures_are_best_effort() {
        let mut writer = FailingWriter;
        let progress = CliInstallProgress::plain("temurin-21", &mut writer);

        progress.resolving();
        progress.download_started(Some(1024));
        progress.advanced(512, Some(1024));
        progress.verifying();
        progress.extracting();
        progress.completed();
    }

    #[test]
    fn interactive_templates_do_not_invent_unknown_totals() {
        assert!(KNOWN_TEMPLATE.contains("{percent}"));
        assert!(KNOWN_TEMPLATE.contains("{total_bytes}"));
        assert!(KNOWN_TEMPLATE.contains("{eta}"));
        assert!(KNOWN_TEMPLATE.contains("{bytes_per_sec}"));
        assert!(!UNKNOWN_TEMPLATE.contains("{percent}"));
        assert!(!UNKNOWN_TEMPLATE.contains("{total_bytes}"));
        assert!(!UNKNOWN_TEMPLATE.contains("{eta}"));
        assert!(UNKNOWN_TEMPLATE.contains("{bytes_per_sec}"));
    }

    #[test]
    fn interactive_known_total_tracks_position_and_clears_before_phase() {
        let progress = CliInstallProgress::interactive_hidden("temurin-21");
        progress.download_started(Some(1024));
        progress.advanced(512, Some(1024));

        let Renderer::Interactive { active, .. } = &progress.renderer else {
            panic!("expected interactive renderer");
        };
        {
            let active = active.borrow();
            let bar = active.as_ref().unwrap();
            assert_eq!(bar.length(), Some(1024));
            assert_eq!(bar.position(), 512);
        }

        progress.verifying();
        assert!(active.borrow().is_none());
    }

    #[test]
    fn interactive_unknown_total_uses_spinner_without_length() {
        let progress = CliInstallProgress::interactive_hidden("temurin-21");
        progress.download_started(None);
        progress.advanced(512, None);

        let Renderer::Interactive { active, .. } = &progress.renderer else {
            panic!("expected interactive renderer");
        };
        let active = active.borrow();
        let bar = active.as_ref().unwrap();
        assert_eq!(bar.length(), None);
        assert_eq!(bar.position(), 512);
    }
}
