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
/// Where scripts\build_engine.cmd builds the engine, under a checkout.
#[cfg(test)]
const BUILT: &str = "build/cmake/Release";

/// The engine the tests load: the file `NAMPLIVI_ENGINE_DLL` names, otherwise this checkout's
/// build, otherwise the build of the checkout `NAMPLIVI_MAIN_CHECKOUT` names at compile time, if any, so
/// that a checkout that leaves the engine alone runs its tests without building one. `Err` says
/// why there is none, the reason a test that needs it prints as it skips.
#[cfg(test)]
pub fn built_engine_dll() -> Result<PathBuf, String> {
    const MAIN_CHECKOUT: Option<&str> = option_env!("NAMPLIVI_MAIN_CHECKOUT");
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
    let main = MAIN_CHECKOUT.map(|main| PathBuf::from(main).join(BUILT).join(DLL));
    [Some(here), main]
        .into_iter()
        .flatten()
        .find(|path| path.is_file())
        .ok_or_else(|| no_engine_message(MAIN_CHECKOUT))
}

/// Why no engine was found: names the main checkout only when the build named one.
#[cfg(test)]
fn no_engine_message(main: Option<&str>) -> String {
    let main = main
        .map(|main| format!(" nor of {main}"))
        .unwrap_or_default();
    format!(
        "no {DLL} in {BUILT} of this checkout{main}: build it with scripts\\build_engine.cmd, or set {DLL_VARIABLE}"
    )
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn the_message_without_a_main_checkout_names_only_this_one() {
        assert_eq!(
            no_engine_message(None),
            "no NampliviEngine.dll in build/cmake/Release of this checkout: build it with scripts\\build_engine.cmd, or set NAMPLIVI_ENGINE_DLL"
        );
    }
}
