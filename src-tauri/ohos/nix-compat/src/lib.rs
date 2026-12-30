// Stronghold 2.0.1 only uses sysconf(PAGE_SIZE). Its nix 0.24 defaults
// also compile unsupported Linux APIs on OHOS. Share russh's newer nix.
pub use nix::{libc, unistd};
