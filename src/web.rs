//! Web pictures: Windows fetches the file (URLDownloadToFile), so Gloss carries no network code of its own.
use std::path::{Path, PathBuf};

/// Where the picture from this address is kept on disk.
pub fn file_for(url: &str) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let ext = path.rsplit('.').next().map(str::to_ascii_lowercase).filter(|e| ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"].contains(&e.as_str())).unwrap_or_else(|| "png".into());
    let dir = std::env::temp_dir().join("gloss-pictures");
    let _ = std::fs::create_dir_all(&dir);
    dir.join(format!("{:016x}.{ext}", h.finish()))
}

/// Downloads one address to one file. False when it did not work.
pub fn fetch(url: &str, to: &Path) -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::System::Com::IBindStatusCallback;
        use windows::Win32::System::Com::Urlmon::URLDownloadToFileW;
        use windows::core::{HSTRING, IUnknown};
        let to = HSTRING::from(to.as_os_str());
        unsafe { URLDownloadToFileW(None::<&IUnknown>, &HSTRING::from(url), &to, 0, None::<&IBindStatusCallback>).is_ok() }
    }
    #[cfg(not(windows))]
    {
        let _ = (url, to);
        false
    }
}
