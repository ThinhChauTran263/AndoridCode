//! Zero-allocation-path standalone PTY child helper.
//!
//! Packaged inside `jniLibs/<abi>/libandroidcode_pty_helper.so` (`extractNativeLibs="true"`)
//! and invoked via `posix_spawn` from `:core` so ART JVM + Tokio never call raw process forking.
//!
//! Invocation protocol:
//!   ac-pty-helper <slave_fd> <cwd> <program> [args...]

#[cfg(unix)]
fn main() {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if args.len() < 4 {
        std::process::exit(126);
    }

    let slave_fd: libc::c_int = match args[1].to_string_lossy().parse::<libc::c_int>() {
        Ok(fd) if fd >= 0 => fd,
        _ => std::process::exit(126),
    };

    let cwd_c = match CString::new(args[2].as_bytes()) {
        Ok(s) => s,
        Err(_) => std::process::exit(126),
    };
    let prog_c = match CString::new(args[3].as_bytes()) {
        Ok(s) => s,
        Err(_) => std::process::exit(126),
    };

    let mut argv_c: Vec<CString> = Vec::with_capacity(args.len().saturating_sub(3));
    for a in &args[3..] {
        match CString::new(a.as_bytes()) {
            Ok(c) => argv_c.push(c),
            Err(_) => std::process::exit(126),
        }
    }
    let mut argv_ptrs: Vec<*const libc::c_char> = argv_c.iter().map(|s| s.as_ptr()).collect();
    argv_ptrs.push(std::ptr::null());

    // SAFETY: Standalone single-threaded helper process invoked via posix_spawn.
    // All operations below are direct POSIX syscalls before execvp.
    unsafe {
        // Restore default signal dispositions (Rust/Tokio parent ignores SIGPIPE).
        for sig in [
            libc::SIGPIPE,
            libc::SIGINT,
            libc::SIGQUIT,
            libc::SIGTSTP,
            libc::SIGTTIN,
            libc::SIGTTOU,
            libc::SIGCHLD,
        ] {
            let _ = libc::signal(sig, libc::SIG_DFL);
        }

        if libc::setsid() < 0 {
            libc::_exit(125);
        }
        // Attach slave PTY as controlling terminal (TIOCSCTTY).
        let _ = libc::ioctl(slave_fd, libc::TIOCSCTTY as _, 0);

        if libc::dup2(slave_fd, libc::STDIN_FILENO) < 0
            || libc::dup2(slave_fd, libc::STDOUT_FILENO) < 0
            || libc::dup2(slave_fd, libc::STDERR_FILENO) < 0
        {
            libc::_exit(124);
        }
        if slave_fd > libc::STDERR_FILENO {
            libc::close(slave_fd);
        }

        if libc::chdir(cwd_c.as_ptr()) != 0 {
            libc::_exit(123);
        }

        libc::execvp(prog_c.as_ptr(), argv_ptrs.as_ptr());
        libc::_exit(127);
    }
}

#[cfg(not(unix))]
fn main() {
    eprintln!("ac-pty-helper is a POSIX/Android helper binary");
    std::process::exit(0);
}
