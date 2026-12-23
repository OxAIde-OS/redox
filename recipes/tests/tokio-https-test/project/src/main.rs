// tokio/mio HTTPS client smoke test: usage tokio-https-test HOST:PORT CERT.pem [N]
// N concurrent TLS GETs on a multi-thread runtime; prints "HTTPS OK n=.. fail=.." and "HTTPSTEST DONE".
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::{rustls, TlsConnector};

async fn one(addr: String, conn: TlsConnector, i: usize) -> Result<usize, String> {
    eprintln!("#{i} connecting");
    let tcp = tokio::time::timeout(std::time::Duration::from_secs(15), TcpStream::connect(&addr))
        .await
        .map_err(|_| format!("#{i} tcp connect timeout"))?
        .map_err(|e| format!("#{i} tcp connect error: {e}"))?;
    eprintln!("#{i} tcp connected");
    let name = rustls::pki_types::ServerName::try_from("localhost").unwrap();
    let mut tls = conn.connect(name, tcp).await.map_err(|e| format!("#{i} tls: {e}"))?;
    eprintln!("#{i} tls up");
    tls.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await
        .map_err(|e| format!("#{i} write: {e}"))?;
    eprintln!("#{i} request sent");
    let mut buf = Vec::new();
    let _ = tls.read_to_end(&mut buf).await; // close_notify may be missing
    if buf.starts_with(b"HTTP/1.") && buf.windows(6).any(|w| w == b" 200 O") {
        Ok(buf.len())
    } else {
        Err(format!("#{i} bad response ({} bytes)", buf.len()))
    }
}

#[tokio::main(flavor = "multi_thread", worker_threads = 4)]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let addr = a[1].clone();
    let pem = std::fs::read(&a[2]).expect("cert");
    let n: usize = a.get(3).map(|s| s.parse().unwrap()).unwrap_or(8);
    let mut roots = rustls::RootCertStore::empty();
    let der = {
        let s = String::from_utf8(pem).unwrap();
        let b64: String = s.lines().filter(|l| !l.starts_with("-----")).collect();
        // minimal base64 decode
        let t = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = Vec::new();
        let (mut acc, mut bits) = (0u32, 0);
        for c in b64.bytes() {
            if let Some(v) = t.iter().position(|&x| x == c) {
                acc = (acc << 6) | v as u32;
                bits += 6;
                if bits >= 8 {
                    bits -= 8;
                    out.push((acc >> bits) as u8);
                    acc &= (1 << bits) - 1;
                }
            }
        }
        out
    };
    roots.add(rustls::pki_types::CertificateDer::from(der)).expect("root");
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let conn = TlsConnector::from(Arc::new(cfg));
    let t0 = std::time::Instant::now();
    let mut ok = 0;
    let mut fail = 0;
    // sequential first (connect, TLS, close, reuse fd numbers), then concurrent
    for i in 0..3 {
        match tokio::time::timeout(std::time::Duration::from_secs(30), one(addr.clone(), conn.clone(), i)).await.unwrap_or(Err(format!("#{i} overall timeout"))) {
            Ok(_) => ok += 1,
            Err(e) => { fail += 1; eprintln!("FAIL {e}"); }
        }
    }
    let mut hs = Vec::new();
    for i in 0..n {
        hs.push(tokio::spawn(one(addr.clone(), conn.clone(), 100 + i)));
    }
    for h in hs {
        match h.await.unwrap() {
            Ok(_) => ok += 1,
            Err(e) => { fail += 1; eprintln!("FAIL {e}"); }
        }
    }
    eprintln!("HTTPS OK n={ok} fail={fail} in {} ms", t0.elapsed().as_millis());
    eprintln!("HTTPSTEST DONE fail={fail}");
}
