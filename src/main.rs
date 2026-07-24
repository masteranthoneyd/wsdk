use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};

use indicatif::ProgressDrawTarget;

fn main() {
    let interactive_stderr = io::stderr().is_terminal();
    let progress_draw_target = interactive_stderr.then(|| ProgressDrawTarget::stderr_with_hz(10));
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr();
    let code = wsdk::run(
        std::env::args_os().collect::<Vec<OsString>>(),
        &mut stdout,
        &mut stderr,
        progress_draw_target,
    );
    let _ = stdout.flush();
    let _ = stderr.flush();
    if code != 0 {
        std::process::exit(code);
    }
}
