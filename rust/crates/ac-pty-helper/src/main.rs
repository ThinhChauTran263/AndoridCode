//! Zero-allocation-path standalone PTY child helper.
//!
//! Packaged inside `jniLibs/<abi>/libandroidcode_pty_helper.so` (`extractNativeLibs="true"`)
//! and invoked via `posix_spawn` from `:core` so ART JVM + Tokio never call raw process forking.
//!
//! Invocation protocol:
//!   ac-pty-helper <slave_fd> <cwd> <program> [args...]

#[cfg(any(target_os = "android", target_os = "linux"))]
#[repr(C)]
struct SockFilter {
    code: u16,
    jt: u8,
    jf: u8,
    k: u32,
}

#[cfg(any(target_os = "android", target_os = "linux"))]
#[repr(C)]
struct SockFprog {
    len: u16,
    filter: *const SockFilter,
}

/// V21.3 H1: Install `PR_SET_NO_NEW_PRIVS` + 9-instruction seccomp-BPF filter returning
/// `EPERM` for any `ioctl` whose request is a Binder command (`_IOC_TYPE(req) == 'b'`,
/// (`_IOC_TYPE(req) == 'b'`, i.e. `0x6200`) or any mismatched syscall architecture.
/// `AF_UNIX` and non-Binder `ioctl`s stay allowed so PTY/DNS/POSIX tools keep working.
#[cfg(any(target_os = "android", target_os = "linux"))]
unsafe fn install_binder_seccomp_filter() -> bool {
    const PR_SET_SECCOMP: libc::c_int = 22;
    const PR_SET_NO_NEW_PRIVS: libc::c_int = 38;
    const SECCOMP_MODE_FILTER: libc::c_ulong = 2;
    const BPF_LD_W_ABS: u16 = 0x20;
    const BPF_JMP_JEQ_K: u16 = 0x15;
    const BPF_ALU_AND_K: u16 = 0x54;
    const BPF_RET_K: u16 = 0x06;
    const SECCOMP_RET_ERRNO_EPERM: u32 = 0x0005_0001;
    const SECCOMP_RET_ALLOW: u32 = 0x7fff_0000;

    #[cfg(target_arch = "x86_64")]
    const EXPECTED_ARCH: u32 = 0xC000_003E;
    #[cfg(target_arch = "x86_64")]
    const SYS_IOCTL: u32 = 16;

    #[cfg(target_arch = "aarch64")]
    const EXPECTED_ARCH: u32 = 0xC000_00B7;
    #[cfg(target_arch = "aarch64")]
    const SYS_IOCTL: u32 = 29;

    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        return false;
    }

    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    {
        let filter: [SockFilter; 9] = [
            // 0: load seccomp_data.arch (offset 4)
            SockFilter { code: BPF_LD_W_ABS, jt: 0, jf: 0, k: 4 },
            // 1: arch == EXPECTED_ARCH ? 2 : 7 (EPERM)
            SockFilter { code: BPF_JMP_JEQ_K, jt: 0, jf: 5, k: EXPECTED_ARCH },
            // 2: load seccomp_data.nr (offset 0)
            SockFilter { code: BPF_LD_W_ABS, jt: 0, jf: 0, k: 0 },
            // 3: nr == SYS_IOCTL ? 4 : 8 (ALLOW)
            SockFilter { code: BPF_JMP_JEQ_K, jt: 0, jf: 4, k: SYS_IOCTL },
            // 4: load low 32 bits of seccomp_data.args[1] (ioctl request, offset 24)
            SockFilter { code: BPF_LD_W_ABS, jt: 0, jf: 0, k: 24 },
            // 5: mask _IOC_TYPE byte (bits 8..15)
            SockFilter { code: BPF_ALU_AND_K, jt: 0, jf: 0, k: 0x0000_FF00 },
            // 6: (req & 0xFF00) == 0x6200 ('b' << 8) ? 7 (EPERM) : 8 (ALLOW)
            SockFilter { code: BPF_JMP_JEQ_K, jt: 0, jf: 1, k: 0x0000_6200 },
            // 7: return SECCOMP_RET_ERRNO | EPERM
            SockFilter { code: BPF_RET_K, jt: 0, jf: 0, k: SECCOMP_RET_ERRNO_EPERM },
            // 8: return SECCOMP_RET_ALLOW
            SockFilter { code: BPF_RET_K, jt: 0, jf: 0, k: SECCOMP_RET_ALLOW },
        ];
        if libc::prctl(PR_SET_NO_NEW_PRIVS, 1 as libc::c_ulong, 0 as libc::c_ulong, 0 as libc::c_ulong, 0 as libc::c_ulong) != 0 {
            return false;
        }
        let prog = SockFprog {
            len: filter.len() as u16,
            filter: filter.as_ptr(),
        };
        libc::prctl(
            PR_SET_SECCOMP,
            SECCOMP_MODE_FILTER,
            &prog as *const SockFprog as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
        ) == 0
    }
}

#[cfg(all(any(target_os = "android", target_os = "linux"), feature = "knockout"))]
fn is_shell_seccomp_knocked_out() -> bool {
    std::env::var("AC_KNOCKOUT")
        .map(|v| v.trim() == "shell_seccomp")
        .unwrap_or(false)
}

#[cfg(all(any(target_os = "android", target_os = "linux"), not(feature = "knockout")))]
#[inline(always)]
fn is_shell_seccomp_knocked_out() -> bool {
    false
}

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

        #[cfg(any(target_os = "android", target_os = "linux"))]
        {
            if !is_shell_seccomp_knocked_out() && !install_binder_seccomp_filter() {
                libc::_exit(122);
            }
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
