use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};

fn main() {
    let interactive_stderr = io::stderr().is_terminal();
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr();
    let code = wsdk::run(
        std::env::args_os().collect::<Vec<OsString>>(),
        &mut stdout,
        &mut stderr,
        interactive_stderr,
    );
    let _ = stdout.flush();
    let _ = stderr.flush();
    if code != 0 {
        std::process::exit(code);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn entrypoint_does_not_hold_the_global_stderr_lock_during_progress() {
        let source = include_str!("main.rs");
        let long_lived_lock = ["io::stderr()", ".lock()"].concat();

        assert!(!source.contains(&long_lived_lock));
    }
}
