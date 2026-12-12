//! Records the git commits (app and core) and the build date for the
//! version shown in the title bar and the About window.

use std::process::Command;

fn git(dir: &str, args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).current_dir(dir).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn commit(dir: &str) -> String {
    let c = git(dir, &["rev-parse", "--short", "HEAD"]).unwrap_or_else(|| "unknown".into());
    let dirty = git(dir, &["status", "--porcelain", "--untracked-files=no"]).map(|s| !s.is_empty()).unwrap_or(false);
    if dirty {
        format!("{c}+changes")
    } else {
        c
    }
}

/// UTC date "YYYY-MM-DD HH:MM" without extra crates.
fn build_date() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // civil from days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02} UTC", rem / 3600, rem % 3600 / 60)
}

fn main() {
    let here = env!("CARGO_MANIFEST_DIR");
    let core = format!("{here}/../xgworks-core");
    println!("cargo:rustc-env=APP_COMMIT={}", commit(here));
    println!("cargo:rustc-env=APP_CORE_COMMIT={}", commit(&core));
    println!("cargo:rustc-env=APP_BUILD_DATE={}", build_date());
    for f in [format!("{here}/.git/HEAD"), format!("{here}/.git/index"), format!("{core}/.git/HEAD"), format!("{core}/.git/index")] {
        println!("cargo:rerun-if-changed={f}");
    }
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_FEATURE_SC88").is_some() {
        link_88emu();
    }
}

/// Links the 88emu engine built with CMake (gearmulator, target 88lib).
/// `EMU88_LIB_DIR` is its build folder: with MSVC every `.lib` under it is
/// linked (the order does not matter there); elsewhere the one archive
/// `lib88emu.a` made by the target `88emu_bundle`.
fn link_88emu() {
    println!("cargo:rerun-if-env-changed=EMU88_LIB_DIR");
    let Ok(dir) = std::env::var("EMU88_LIB_DIR") else {
        // `cargo check` needs no library; a real build then fails at linking
        println!("cargo:warning=feature sc88: EMU88_LIB_DIR is not set (the CMake build folder of gearmulator) - the program will not link");
        return;
    };
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if msvc {
        let mut libs = Vec::new();
        collect(std::path::Path::new(&dir), &mut libs);
        assert!(!libs.is_empty(), "no .lib files under EMU88_LIB_DIR={dir}");
        for l in libs {
            let parent = l.parent().unwrap().display().to_string();
            let name = l.file_stem().unwrap().to_string_lossy().to_string();
            println!("cargo:rustc-link-search=native={parent}");
            println!("cargo:rustc-link-lib=static={name}");
        }
    } else {
        let mut libs = Vec::new();
        collect(std::path::Path::new(&dir), &mut libs);
        let bundle = libs.into_iter().find(|l| l.file_name().is_some_and(|n| n == "lib88emu.a")).expect("lib88emu.a not found: build the target 88emu_bundle");
        println!("cargo:rustc-link-search=native={}", bundle.parent().unwrap().display());
        println!("cargo:rustc-link-lib=static=88emu");
        let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
        println!("cargo:rustc-link-lib={}", if os == "macos" { "c++" } else { "stdc++" });
    }
}

fn collect(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(d) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != "CMakeFiles") {
                collect(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "lib" || x == "a") {
            out.push(p);
        }
    }
}
