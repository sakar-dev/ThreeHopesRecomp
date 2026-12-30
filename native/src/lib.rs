//! Linked into the locally generated Windows game. Called before Kirikae
//! starts the guest, Vulkan, audio or any worker threads.
use std::{env, fs, path::PathBuf};
use std::io::Write;

fn data_dir(override_dir: Option<std::ffi::OsString>) -> PathBuf {
    override_dir
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| env::current_exe().unwrap().with_file_name("recompdata"))
}

pub fn install() {
    let data = data_dir(env::var_os("RECOMPLAUNCHER_DATA"));
    let cache = data.join("cache");
    let saves = data.join("saves");
    for dir in [&cache, &saves] {
        if let Err(err) = fs::create_dir_all(dir) {
            eprintln!("Three Hopes: cannot create {}: {err}", dir.display());
            std::process::exit(4);
        }
    }
    // A panic crossing the guest ABI becomes a generic abort in Windows'
    // minidump. Record the original location before unwinding removes it.
    let log = cache.join("panic.log");
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(&log) {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default().as_secs();
            let _ = writeln!(file, "{now} pid={} thread={:?} {info}",
                std::process::id(), std::thread::current().name());
            let _ = writeln!(file, "{}", std::backtrace::Backtrace::force_capture());
        }
        previous(info);
    }));
    // SAFETY: this is the single-threaded Windows process entry point.
    unsafe {
        env::set_var("KIRIKAE_SAVES", saves);
        env::set_var("KIRIKAE_PIPELINE_CACHE", cache.join("pipelines.bin"));
        env::set_var("KIRIKAE_PROFILE", cache.join("three-hopes.profile"));
        env::set_var("KIRIKAE_COVERAGE", cache.join("coverage.json"));
        env::set_var("KIRIKAE_COVERAGE_EVENTS", "0");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_path_wins() {
        let path = PathBuf::from(r"C:\Local Games\custom data");
        assert_eq!(data_dir(Some(path.clone().into_os_string())), path);
    }

    #[test]
    fn empty_override_uses_portable_default() {
        let beside_exe = env::current_exe().unwrap().with_file_name("recompdata");
        assert_eq!(data_dir(None), beside_exe);
        assert_eq!(data_dir(Some(Default::default())), beside_exe);
    }
}
