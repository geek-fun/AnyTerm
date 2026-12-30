// nix exposes renameat2 only on glibc. The HarmonyOS NDK exports it too.
// Keep the atomic no-overwrite guarantee for IronRDP's redirected drive.
pub use nix::*;
#[cfg(feature = "fs")]
pub mod fcntl {
    use nix::errno::Errno;
    pub use nix::fcntl::*;
    use std::{
        ffi::{c_char, CString},
        os::fd::{AsRawFd, BorrowedFd},
    };

    pub struct RenameFlags(u32);
    impl RenameFlags {
        pub const RENAME_NOREPLACE: Self = Self(1);
    }

    pub fn renameat2(
        source: BorrowedFd<'_>,
        from: &str,
        destination: BorrowedFd<'_>,
        to: &str,
        flags: RenameFlags,
    ) -> nix::Result<()> {
        extern "C" {
            #[link_name = "renameat2"]
            fn rename(
                source: i32,
                from: *const c_char,
                destination: i32,
                to: *const c_char,
                flags: u32,
            ) -> i32;
        }
        let from = CString::new(from).map_err(|_| Errno::EINVAL)?;
        let to = CString::new(to).map_err(|_| Errno::EINVAL)?;
        // SAFETY: Both borrowed descriptors and NUL-terminated names outlive this call.
        Errno::result(unsafe {
            rename(
                source.as_raw_fd(),
                from.as_ptr(),
                destination.as_raw_fd(),
                to.as_ptr(),
                flags.0,
            )
        })
        .map(|_| ())
    }
}
