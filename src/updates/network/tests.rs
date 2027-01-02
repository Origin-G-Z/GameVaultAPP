use super::*;
use std::io::Read;
use std::net::{TcpListener, TcpStream};

fn server(handler: impl FnOnce(TcpStream, String) + Send + 'static) -> Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let addr = listener.local_addr()?;
    thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
            let mut data = Vec::new();
            let mut part = [0; 1024];
            while data.len() < 16 * 1024 && !data.windows(4).any(|b| b == b"\r\n\r\n") {
                let Ok(n) = stream.read(&mut part) else {
                    return;
                };
                if n == 0 {
                    return;
                }
                data.extend_from_slice(&part[..n])
            }
            handler(stream, String::from_utf8_lossy(&data).into_owned());
        }
    });
    Ok(format!("http://{addr}/fixture"))
}

fn dummy() -> Result<(Release, Vec<u8>)> {
    let mut data = vec![7; 8192];
    data[..2].copy_from_slice(b"MZ");
    data[60..64].copy_from_slice(&80u32.to_le_bytes());
    data[80..86].copy_from_slice(b"PE\0\0\x64\x86");
    Ok((
        Release {
            asset: 1,
            download_url: String::new(),
            version: "2.1.0".into(),
            notes: String::new(),
            compatible: true,
            size: data.len(),
            digest: sha256(&data)?,
        },
        data,
    ))
}

#[test]
fn stall_before_headers_cancels_without_waiting_for_server() -> Result<()> {
    let (stop, rx) = mpsc::channel::<()>();
    let url = server(move |_, _| {
        let _ = rx.recv_timeout(Duration::from_secs(5));
    })?;
    let cancel = AtomicBool::new(false);
    let client = Client::new(&cancel, Instant::now() + Duration::from_secs(5))?;
    let start = Instant::now();
    let failure = client
        .get(&url, "text/plain", 0, start + Duration::from_millis(450))
        .unwrap_err();
    drop(stop);
    assert!(failure.to_string().contains("没有响应"), "{failure:#}");
    assert!(start.elapsed() < Duration::from_secs(3));
    Ok(())
}

#[test]
fn cancelling_a_blocked_read_does_not_need_another_chunk() -> Result<()> {
    let (stop, rx) = mpsc::channel::<()>();
    let url = server(move |mut stream, _| {
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\npart");
        let _ = rx.recv_timeout(Duration::from_secs(5));
    })?;
    let cancel = Arc::new(AtomicBool::new(false));
    let client = Client::new(&cancel, Instant::now() + Duration::from_secs(6))?;
    let res = client.get(&url, "text/plain", 0, client.until)?;
    let marker = cancel.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        marker.store(true, Ordering::Release);
    });
    let start = Instant::now();
    let err = client
        .read(&res, &mut vec![], 1000, STALL, client.until, |_| {})
        .unwrap_err();
    drop(stop);
    assert!(err.to_string().contains("取消"), "{err:#}");
    assert!(start.elapsed() < Duration::from_secs(2));
    Ok(())
}

#[test]
fn body_stall_keeps_the_received_prefix() -> Result<()> {
    let (stop, rx) = mpsc::channel::<()>();
    let url = server(move |mut stream, _| {
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\npart");
        let _ = rx.recv_timeout(Duration::from_secs(5));
    })?;
    let flag = AtomicBool::new(false);
    let c = Client::new(&flag, Instant::now() + Duration::from_secs(6))?;
    let res = c.get(&url, "text/plain", 0, c.until)?;
    let mut out = vec![];
    let err = c
        .read(
            &res,
            &mut out,
            1000,
            Duration::from_millis(400),
            c.until,
            |_| {},
        )
        .unwrap_err();
    drop(stop);
    assert!(err.to_string().contains("没有响应"), "{err:#}");
    assert_eq!(out, b"part");
    Ok(())
}

#[test]
fn slow_drip_cannot_extend_the_global_deadline() -> Result<()> {
    let url = server(|mut stream, _| {
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 999\r\n\r\n");
        for _ in 0..60 {
            if stream.write_all(b"x").is_err() {
                break;
            }
            thread::sleep(Duration::from_millis(80));
        }
    })?;
    let flag = AtomicBool::new(false);
    let mut c = Client::new(&flag, Instant::now() + Duration::from_secs(5))?;
    let res = c.get(&url, "text/plain", 0, c.until)?;
    c.until = Instant::now() + Duration::from_millis(700);
    let mut out = vec![];
    let err = c
        .read(&res, &mut out, 999, Duration::from_secs(2), c.until, |_| {})
        .unwrap_err();
    assert!(err.to_string().contains("总时限"), "{err:#}");
    assert!(!out.is_empty() && out.len() < 999);
    Ok(())
}

#[test]
fn reconnect_requests_the_missing_suffix_and_checks_digest() -> Result<()> {
    let (release, data) = dummy()?;
    let first = data[..2048].to_vec();
    let suffix = data[2048..].to_vec();
    let start = server(move |mut stream, _| {
        let _ = stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8192\r\nConnection: close\r\n\r\n");
        let _ = stream.write_all(&first);
    })?;
    let (send, seen) = mpsc::channel();
    let end = server(move |mut stream, headers| {
        let _ = send.send(headers);
        let _=stream.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 2048-8191/8192\r\nContent-Length: 6144\r\nConnection: close\r\n\r\n");
        let _ = stream.write_all(&suffix);
    })?;
    let mut out = vec![];
    let mut events = vec![];
    transfer(
        &release,
        &AtomicBool::new(false),
        Instant::now() + Duration::from_secs(8),
        &mut out,
        |p| events.push(p),
        [&start, &end],
    )?;
    assert!(
        seen.recv_timeout(Duration::from_secs(1))?
            .to_ascii_lowercase()
            .contains("range: bytes=2048-")
    );
    assert!(events.iter().any(|p| p.attempt == 2 && p.received == 2048));
    assert_eq!(data, out);
    Ok(())
}

#[test]
fn full_response_restarts_instead_of_appending_and_bad_bytes_are_discarded() -> Result<()> {
    let (release, data) = dummy()?;
    for invalid in [false, true] {
        let mut raw = data.clone();
        if invalid {
            raw[100] ^= 2;
        }
        let url = server(move |mut stream, _| {
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8192\r\n\r\n");
            let _ = stream.write_all(&raw);
        })?;
        let mut out = data[..512].to_vec();
        let result = transfer(
            &release,
            &AtomicBool::new(false),
            Instant::now() + Duration::from_secs(6),
            &mut out,
            |_| {},
            [&url, &url],
        );
        if invalid {
            assert!(result.is_err() && out.is_empty())
        } else {
            result?;
            assert_eq!(out, data)
        }
    }
    assert!(offset_for(206, "bytes 0-8191/8192", 512, 8192).is_err());
    assert!(offset_for(206, "bytes 512-8191/8193", 512, 8192).is_err());
    assert!(offset_for(416, "", 512, 8192).is_err());
    Ok(())
}

#[test]
#[ignore = "download and validate the public GameVault v1.0.0 EXE in memory, without running it"]
fn public_asset() -> Result<()> {
    let r = Release {
        asset: 984500744,
        download_url: format!("{RELEASES}/download/v1.0.0/GameVault-1.0.0-x64.exe"),
        version: "1.0.0".into(),
        notes: String::new(),
        compatible: true,
        size: 13329408,
        digest: "fd05e649a11e161e4939d797a4d22b88320a46d5d4bf7aff1fa9253410193ab7".into(),
    };
    let mut bytes = Vec::new();
    download(
        &r,
        &AtomicBool::new(false),
        Instant::now() + Duration::from_secs(100),
        &mut bytes,
        |_| {},
    )?;
    assert_eq!(bytes.len(), r.size);
    bytes.truncate(r.size - 65536);
    let mut restarted = false;
    download(
        &r,
        &AtomicBool::new(false),
        Instant::now() + Duration::from_secs(100),
        &mut bytes,
        |progress| restarted |= progress.received == 0,
    )?;
    assert_eq!(bytes.len(), r.size);
    println!("Public release range accepted: {}", !restarted);
    Ok(())
}
