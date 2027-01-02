//! Compiles the C++ shim (CFA4-DECKLINK-001 F1b.1, ADR 0019).
//!
//! Exactly one backend is built in:
//! - feature `decklink`: the Desktop Video SDK backend, with the SDK headers and
//!   `DeckLinkAPIDispatch.cpp` (the run-time loader) from `CFA4_DECKLINK_SDK_DIR`;
//! - feature `fake`: the scripted test backend;
//! - neither: the null backend ("not installed").

use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn fail(message: &str) -> ExitCode {
    eprintln!("cfa4-decklink build: {message}");
    ExitCode::FAILURE
}

/// The SDK directory that holds `DeckLinkAPI.h`: the given one, its `include` or `Linux/include`.
fn sdk_include(root: &Path) -> Option<PathBuf> {
    ["", "include", "Linux/include"].iter().map(|d| root.join(d)).find(|p| p.join("DeckLinkAPI.h").is_file())
}

fn main() -> ExitCode {
    println!("cargo:rerun-if-changed=shim");
    println!("cargo:rerun-if-env-changed=CFA4_DECKLINK_SDK_DIR");
    let decklink = std::env::var_os("CARGO_FEATURE_DECKLINK").is_some();
    let fake = std::env::var_os("CARGO_FEATURE_FAKE").is_some();
    if decklink && fake {
        return fail("the features `decklink` and `fake` exclude each other");
    }
    let mut build = cc::Build::new();
    build.cpp(true).std("c++17").warnings(true).include("shim").file("shim/shim.cpp");
    if decklink {
        let Some(root) = std::env::var_os("CFA4_DECKLINK_SDK_DIR").map(PathBuf::from) else {
            return fail("the feature `decklink` needs CFA4_DECKLINK_SDK_DIR (the Desktop Video SDK directory; see docs/decklink.md 1.2)");
        };
        let Some(inc) = sdk_include(&root) else {
            return fail(&format!("no DeckLinkAPI.h under {} (tried ., include, Linux/include)", root.display()));
        };
        let dispatch = inc.join("DeckLinkAPIDispatch.cpp");
        if !dispatch.is_file() {
            return fail(&format!("{} is missing", dispatch.display()));
        }
        build.include(&inc).file("shim/sdk_backend.cpp").file(dispatch);
        // the SDK's own files are not ours to make warning-free
        build.warnings(false);
    } else if fake {
        build.define("CFA4_DL_FAKE", None).file("shim/fake_backend.cpp");
    } else {
        build.file("shim/backend_null.cpp");
    }
    build.compile("cfa4_decklink_shim");
    ExitCode::SUCCESS
}
