//! The OS login session this process runs in, so a second launch from another session of
//! the same account is refused instead of forwarded (FR-033; ADR 0004).
//!
//! | OS | Source |
//! |----|--------|
//! | Linux | `XDG_SESSION_ID`; in Flatpak, read on the host with `flatpak-spawn --host` |
//! | macOS | audit session ID (`getaudit_addr`) |
//! | Windows | `ProcessIdToSessionId` |
//!
//! `None` means unknown (for example CI machines without logind); an unknown session is
//! treated as the same session.

/// The current session's ID, if it can be found.
#[must_use]
pub fn current() -> Option<String> {
    imp::current().filter(|s| !s.is_empty())
}

/// Whether two sessions are the same; unknown on either side counts as the same.
#[must_use]
pub fn same(a: Option<&str>, b: Option<&str>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a == b,
        _ => true,
    }
}

#[cfg(target_os = "linux")]
mod imp {
    pub fn current() -> Option<String> {
        if let Ok(id) = std::env::var("XDG_SESSION_ID") {
            return Some(id);
        }
        if !rooty_settings::paths::in_flatpak() {
            return None;
        }
        let out = std::process::Command::new("flatpak-spawn")
            .args(["--host", "printenv", "XDG_SESSION_ID"])
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)] // One libc call with a fixed-size output struct, verified in spike T011.
mod imp {
    #[repr(C)]
    #[allow(clippy::struct_field_names)] // names follow <bsm/audit.h>
    struct AuditinfoAddr {
        ai_auid: u32,
        ai_mask: [u32; 2],
        ai_termid: [u32; 6],
        ai_asid: i32,
        ai_flags: u64,
    }

    unsafe extern "C" {
        fn getaudit_addr(info: *mut AuditinfoAddr, len: i32) -> i32;
    }

    pub fn current() -> Option<String> {
        let mut info = AuditinfoAddr {
            ai_auid: 0,
            ai_mask: [0; 2],
            ai_termid: [0; 6],
            ai_asid: 0,
            ai_flags: 0,
        };
        let len = i32::try_from(std::mem::size_of::<AuditinfoAddr>()).ok()?;
        // SAFETY: `info` is a valid, writable struct of exactly `len` bytes.
        let rc = unsafe { getaudit_addr(&raw mut info, len) };
        (rc == 0).then(|| info.ai_asid.to_string())
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // One kernel32 call writing a u32, verified in spike T011.
mod imp {
    unsafe extern "system" {
        fn ProcessIdToSessionId(pid: u32, session: *mut u32) -> i32;
    }

    pub fn current() -> Option<String> {
        let mut session = 0u32;
        // SAFETY: `session` is a valid, writable u32.
        let ok = unsafe { ProcessIdToSessionId(std::process::id(), &raw mut session) };
        (ok != 0).then(|| session.to_string())
    }
}
