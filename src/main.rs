use std::ffi::OsString;
use std::io::{self, Write};

fn main() {
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    let code = wsdk::run(
        std::env::args_os().collect::<Vec<OsString>>(),
        &mut stdout,
        &mut stderr,
    );
    let _ = stdout.flush();
    let _ = stderr.flush();
    if code != 0 {
        std::process::exit(code);
    }
}
