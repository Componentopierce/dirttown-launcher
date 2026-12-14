//! Reconnect within the same verified transfer, retaining the prefix in the staging file.
use super::*;
use std::io::{self, ErrorKind};
pub(super) fn check_space(dir: &Path, requested: u64) -> Res<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let path = dir
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>();
        let mut free = 0;
        // SAFETY: terminated path and writable byte count. Other outputs are optional.
        let ok = unsafe {
            windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
                path.as_ptr(),
                &mut free,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if ok != 0 && free < requested {
            return Err(format!("Need {} MB for downloads on this drive, only {} MB available. Free space and retry.",requested.div_ceil(1_000_000),free/1_000_000));
        }
    }
    Ok(())
}
fn matches_range(header: &str, offset: u64, total: u64) -> bool {
    total > offset && header == format!("bytes {offset}-{}/{total}", total - 1)
}
pub(super) struct Stream<'a> {
    asset: &'a Asset,
    source: Option<Box<dyn Read + Send + Sync>>,
    offset: u64,
    attempts: u8,
    stop: &'a AtomicBool,
    pr: &'a Progress,
}
impl<'a> Stream<'a> {
    pub(super) fn new(asset: &'a Asset, stop: &'a AtomicBool, pr: &'a Progress) -> Self {
        Self {
            asset,
            source: None,
            offset: 0,
            attempts: 0,
            stop,
            pr,
        }
    }
}
impl Read for Stream<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            if self.stop.load(Ordering::Relaxed) {
                return Err(io::Error::new(ErrorKind::Interrupted, "Cancelled"));
            }
            if self.source.is_none() {
                if self.attempts >= 3 {
                    return Err(io::Error::other(
                        "Connection interrupted three times. Retry when online.",
                    ));
                }
                self.attempts += 1;
                if self.attempts > 1 {
                    self.pr.say(&format!(
                        "Retry {} of 2   /   {}",
                        self.attempts - 1,
                        self.asset.name
                    ))
                }
                let mut req = agent()
                    .get(&self.asset.url)
                    .set("User-Agent", &ua())
                    .set("Accept", "application/octet-stream")
                    .set("Accept-Encoding", "identity");
                if self.offset > 0 {
                    req = req.set("Range", &format!("bytes={}-", self.offset))
                }
                let res = match req.call() {
                    Ok(r) => r,
                    Err(ureq::Error::Transport(_)) => continue,
                    Err(e) => return Err(io::Error::other(e.to_string())),
                };
                if (self.offset > 0
                    && (res.status() != 206
                        || !matches_range(
                            res.header("Content-Range").unwrap_or(""),
                            self.offset,
                            self.asset.size,
                        )))
                    || (self.offset == 0 && res.status() != 200)
                {
                    return Err(io::Error::other(
                        "Server did not return the requested bytes. Restart the download.",
                    ));
                }
                self.source = Some(res.into_reader());
            }
            match self.source.as_mut().unwrap().read(buf) {
                Ok(0) if self.offset < self.asset.size => self.source = None,
                Ok(n) => {
                    self.offset += n as u64;
                    return Ok(n);
                }
                Err(_) if self.asset.size > self.offset => self.source = None,
                Err(e) => return Err(e),
            }
        }
    }
}
#[test]
fn requires_exact_range() {
    assert!(matches_range("bytes 12-99/100", 12, 100));
    for s in ["bytes 0-99/100", "bytes 12-98/99", "bytes 12-99/*", ""] {
        assert!(!matches_range(s, 12, 100))
    }
}
#[test]
fn reconnects_and_verifies() {
    use std::net::TcpListener;
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/test", server.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        for i in 0..2 {
            let (mut socket, _) = server.accept().unwrap();
            let mut request = String::new();
            let mut reader = std::io::BufReader::new(&mut socket);
            while !request.ends_with("\r\n\r\n") {
                if std::io::BufRead::read_line(&mut reader, &mut request).unwrap() == 0 {
                    break;
                }
            }
            if i == 0 {
                socket
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nabc",
                    )
                    .unwrap()
            } else {
                assert!(request.to_lowercase().contains("range: bytes=3-"));
                socket.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 3\r\nConnection: close\r\n\r\ndef").unwrap()
            }
        }
    });
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("test");
    let a = Asset {
        url,
        name: "test".into(),
        size: 6,
        shared_base: false,
        sha256: Some(crate::core::hex(&Sha256::digest(b"abcdef"))),
    };
    download(&a, &path, &Progress::default(), &AtomicBool::new(false)).unwrap();
    worker.join().unwrap();
    assert_eq!(fs::read(path).unwrap(), b"abcdef");
}
