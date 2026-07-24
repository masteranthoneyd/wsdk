pub mod application;
pub mod cli;
pub mod domain;
pub mod error;
pub mod infrastructure;
pub mod provider;

use std::ffi::OsString;
use std::io::Write;

use indicatif::ProgressDrawTarget;

pub fn run<I>(
    args: I,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
    progress_draw_target: Option<ProgressDrawTarget>,
) -> i32
where
    I: IntoIterator<Item = OsString>,
{
    match cli::run(args, stdout, stderr, progress_draw_target) {
        Ok(()) => 0,
        Err(error) => {
            let _ = writeln!(stderr, "{error}");
            error.exit_code()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::run;

    #[test]
    fn successful_output_does_not_write_to_stderr() {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();

        let code = run(
            [OsString::from("wsdk"), OsString::from("version")],
            &mut stdout,
            &mut stderr,
            None,
        );

        assert_eq!(code, 0);
        assert_eq!(String::from_utf8(stdout).unwrap(), "wsdk 0.1.0\n");
        assert!(stderr.is_empty());
    }

    #[test]
    fn final_errors_are_written_only_to_stderr() {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();

        let code = run(
            [OsString::from("wsdk"), OsString::from("unknown")],
            &mut stdout,
            &mut stderr,
            None,
        );

        assert_eq!(code, 2);
        assert!(stdout.is_empty());
        assert!(
            String::from_utf8(stderr)
                .unwrap()
                .contains("unknown command")
        );
    }
}
