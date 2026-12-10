//! Where the engine's DLL is found: its name, the variable that overrides where it is looked for,
//! and, for the tests, the engine built in this checkout or in another one.
//!
//! One file for the application and for its integration tests, which include it by path: a test
//! crate cannot reach the application's modules.

#[cfg(test)]
use std::path::PathBuf;

#[cfg(not(target_os = "macos"))]
pub const DLL: &str = "NampliviEngine.dll";
/// macOS: the engine is a dylib, which scripts/build_engine.sh builds.
#[cfg(target_os = "macos")]
pub const DLL: &str = "libNampliviEngine.dylib";
/// Overrides where the engine's DLL is looked for.
pub const DLL_VARIABLE: &str = "NAMPLIVI_ENGINE_DLL";
/// Where the build script builds the engine, under a checkout.
#[cfg(test)]
const BUILT: &str = "build/cmake/Release";
#[cfg(all(test, windows))]
const BUILD_SCRIPT: &str = "scripts\\build_engine.cmd";
#[cfg(all(test, not(windows)))]
const BUILD_SCRIPT: &str = "scripts/build_engine.sh";

/// The main checkout of the repository this file is in, the first working tree Git lists: this
/// checkout itself when it is no worktree. `None` without Git.
#[cfg(test)]
pub fn main_checkout() -> Option<PathBuf> {
    let listed = std::process::Command::new("git")
        .args(["worktree", "list", "--porcelain"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .stdin(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    let listed = String::from_utf8(listed.stdout).ok()?;
    let first = listed.lines().next()?.strip_prefix("worktree ")?;
    Some(PathBuf::from(first))
}

/// The engine the tests load: the file `NAMPLIVI_ENGINE_DLL` names, otherwise this checkout's
/// build, otherwise the main checkout's, so that a worktree that leaves the engine alone runs its
/// tests without building one. `Err` says why there is none, the reason a test that needs it
/// prints as it skips.
#[cfg(test)]
pub fn built_engine_dll() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os(DLL_VARIABLE).filter(|p| !p.is_empty()) {
        let path = PathBuf::from(path);
        return if path.is_file() {
            Ok(path)
        } else {
            Err(format!(
                "{DLL_VARIABLE} names {}, which does not exist",
                path.display()
            ))
        };
    }
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(BUILT)
        .join(DLL);
    let main_checkout = main_checkout();
    let main = main_checkout
        .as_ref()
        .map(|main| main.join(BUILT).join(DLL));
    [Some(here), main]
        .into_iter()
        .flatten()
        .find(|path| path.is_file())
        .ok_or_else(|| no_engine_message(main_checkout.as_deref()))
}

/// When set, a test that needs the engine, or a program built beside it, fails without it instead
/// of skipping: a run that must exercise the engine then cannot pass on less than the suite.
#[cfg(test)]
pub const REQUIRED_VARIABLE: &str = "NAMPLIVI_REQUIRE_ENGINE";

#[cfg(test)]
fn required() -> bool {
    std::env::var_os(REQUIRED_VARIABLE).is_some_and(|value| !value.is_empty())
}

/// The engine `built_engine_dll` finds, or `None` with the reason printed: the test that asked
/// skips, unless `NAMPLIVI_REQUIRE_ENGINE` is set, when it fails.
// Each includer uses its own share of this file's helpers.
#[cfg(test)]
#[allow(dead_code)]
pub fn engine_or_skip() -> Option<PathBuf> {
    or_skip(built_engine_dll(), required())
}

/// The program `name` built beside `engine`, or `None` as `engine_or_skip` gives it.
#[cfg(test)]
#[allow(dead_code)]
pub fn beside_engine_or_skip(engine: &std::path::Path, name: &str) -> Option<PathBuf> {
    beside(engine, name, required())
}

#[cfg(test)]
fn beside(engine: &std::path::Path, name: &str, required: bool) -> Option<PathBuf> {
    let program = engine.with_file_name(name);
    let found = if program.is_file() {
        Ok(program)
    } else {
        Err(format!(
            "no {name} beside the engine, in {}",
            program.display()
        ))
    };
    or_skip(found, required)
}

#[cfg(test)]
fn or_skip(found: Result<PathBuf, String>, required: bool) -> Option<PathBuf> {
    match found {
        Ok(path) => Some(path),
        Err(reason) if required => panic!("{reason}, and {REQUIRED_VARIABLE} is set"),
        Err(reason) => {
            eprintln!("skipped: {reason}");
            None
        }
    }
}

/// Why no engine was found: names the main checkout only when Git gave one.
#[cfg(test)]
fn no_engine_message(main: Option<&std::path::Path>) -> String {
    let main = main
        .map(|main| format!(" nor of {}", main.display()))
        .unwrap_or_default();
    format!(
        "no {DLL} in {BUILT} of this checkout{main}: build it with {BUILD_SCRIPT}, or set {DLL_VARIABLE}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_without_a_main_checkout_names_only_this_one() {
        let expected = if cfg!(windows) {
            "no NampliviEngine.dll in build/cmake/Release of this checkout: build it with scripts\\build_engine.cmd, or set NAMPLIVI_ENGINE_DLL"
        } else {
            "no libNampliviEngine.dylib in build/cmake/Release of this checkout: build it with scripts/build_engine.sh, or set NAMPLIVI_ENGINE_DLL"
        };
        assert_eq!(no_engine_message(None), expected);
    }

    #[test]
    fn a_missing_engine_skips_the_test_when_it_is_not_required() {
        assert_eq!(or_skip(Err("no engine".to_string()), false), None);
    }

    #[test]
    #[should_panic(expected = "no engine")]
    fn a_missing_engine_fails_the_test_when_it_is_required() {
        or_skip(Err("no engine".to_string()), true);
    }

    #[test]
    #[should_panic(expected = "no plugin_tests beside the engine")]
    fn a_missing_program_beside_the_engine_fails_the_test_when_it_is_required() {
        let engine = std::env::temp_dir()
            .join("namplivi-no-such-build")
            .join(DLL);
        beside(&engine, "plugin_tests", true);
    }

    #[test]
    fn a_program_beside_the_engine_is_found() {
        let engine = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/engine_dll.rs");
        assert_eq!(
            beside(&engine, "main.rs", true),
            Some(engine.with_file_name("main.rs"))
        );
    }

    /// The main checkout holds the repository itself, a `.git` folder, where a worktree has only a
    /// `.git` file that points to it.
    #[test]
    fn the_main_checkout_is_the_one_that_holds_the_repository() {
        let main = main_checkout().expect("a checkout of a Git repository");
        assert!(
            main.join(".git").is_dir(),
            "{} holds no .git folder",
            main.display()
        );
    }
}
