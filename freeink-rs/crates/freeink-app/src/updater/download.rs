//! Downloads the file of a release, and makes sure that it is this file.

use super::{UpdateOffer, CURRENT_VERSION};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Both systems give every user a folder of their own for temporary files.
pub(super) fn folder(version: &str) -> PathBuf {
    std::env::temp_dir().join(format!("freeink-update-{version}"))
}

/// `progress` hears each new percentage.
pub(super) fn download(
    offer: &UpdateOffer,
    mut progress: impl FnMut(u8),
) -> Result<PathBuf, String> {
    if offer.digest.is_empty() {
        return Err("The release has no checksum, so nothing was installed".into());
    }
    let dir = folder(&offer.version);
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create temp folder: {e}"))?;
    let dest = dir.join(&offer.asset_name);
    // No limit on the whole download: that would never finish on a slow line.
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(60))
        .build();
    let resp = agent
        .get(&offer.download_url)
        .set("User-Agent", &format!("FreeInk/{CURRENT_VERSION}"))
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;
    let total = resp
        .header("Content-Length")
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(offer.size);
    let mut reader = resp.into_reader();
    let mut out = File::create(&dest).map_err(|e| format!("Failed to create temp file: {e}"))?;
    let mut buf = [0u8; 65536];
    let mut downloaded: u64 = 0;
    let mut last = 0;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Read error during download: {e}"))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])
            .map_err(|e| format!("Write error during download: {e}"))?;
        downloaded += n as u64;
        if let Some(percent) = downloaded.saturating_mul(100).checked_div(total) {
            let percent = percent.min(100) as u8;
            if percent != last {
                last = percent;
                progress(percent);
            }
        }
    }
    if downloaded == 0 {
        return Err("Downloaded file is empty".into());
    }
    if offer.size > 0 && downloaded != offer.size {
        return Err("The download is incomplete".into());
    }
    Ok(dest)
}

/// Only the file that the release names may run. Windows lets nobody change or replace it while the
/// result is kept.
pub(super) fn check(file: &Path, digest: &str) -> Result<File, String> {
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 1); // FILE_SHARE_READ
    let mut file = options
        .open(file)
        .map_err(|e| format!("Cannot read the download: {e}"))?;
    let mut hash = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hash.update(&buf[..n]),
            Err(e) => return Err(format!("Cannot read the download: {e}")),
        }
    }
    let hash: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if digest != format!("sha256:{hash}") {
        return Err("The download does not match the release".into());
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn only_the_whole_file_of_the_release_is_accepted() {
        const GOOD: &str =
            "sha256:2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let offer = UpdateOffer {
            version: format!("test-{}", uuid::Uuid::new_v4()),
            asset_name: "new".into(),
            download_url: format!("http://{}/", server.local_addr().unwrap()),
            size: 5,
            digest: GOOD.into(),
        };
        // The connection may end before everything is there.
        let get = |length: usize, body: &'static str| {
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    let (mut to, _) = server.accept().unwrap();
                    let _ = to.read(&mut [0; 1024]);
                    let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\n\r\n");
                    to.write_all((head + body).as_bytes()).unwrap();
                });
                let mut last = 0;
                download(&offer, |percent| last = percent).map(|file| (file, last))
            })
        };
        assert!(get(5, "hel").is_err());
        assert!(get(3, "hel").is_err());
        assert!(get(0, "").is_err());
        let (file, last) = get(5, "hello").unwrap();
        assert_eq!(last, 100);
        assert!(check(&file, "").is_err());
        assert!(check(&file, "sha256:00").is_err());
        let kept = check(&file, GOOD).unwrap();
        #[cfg(windows)]
        assert!(fs::write(&file, "other").is_err() && fs::remove_file(&file).is_err());
        drop(kept);
        // Changed after the download.
        fs::write(&file, "other").unwrap();
        assert!(check(&file, GOOD).is_err());
        fs::remove_dir_all(folder(&offer.version)).unwrap();
        // Without a checksum nothing is downloaded.
        let digest = String::new();
        assert!(download(&UpdateOffer { digest, ..offer }, |_| ()).is_err());
    }
}
