#![cfg(windows)]
use simple_dns::{Name, Packet, PacketFlag, QCLASS, QTYPE, Question, RCODE, TYPE};
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream, UdpSocket},
    os::windows::fs::OpenOptionsExt,
    path::PathBuf,
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};
use study_window_host::study_browser::{atomic, epoch};
struct Fixture(PathBuf, Child);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.1.kill();
        let _ = self.1.wait();
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn packet(name: &str) -> Vec<u8> {
    let mut p = Packet::new_query(1234);
    p.questions.push(Question::new(
        Name::new(name).unwrap(),
        QTYPE::TYPE(TYPE::A),
        QCLASS::CLASS(simple_dns::CLASS::IN),
        false,
    ));
    p.build_bytes_vec().unwrap()
}
#[test]
fn real_resolver_tracks_session_and_releases_on_wizard_exit() {
    let upstream = UdpSocket::bind("127.0.0.1:0").unwrap();
    let address = upstream.local_addr().unwrap();
    let tcp = TcpListener::bind(address).unwrap();
    fn echo(b: &mut [u8]) {
        b[2] |= 128
    }
    thread::spawn(move || {
        let mut b = [0; 4096];
        while let Ok((n, peer)) = upstream.recv_from(&mut b) {
            echo(&mut b[..n]);
            let _ = upstream.send_to(&b[..n], peer);
        }
    });
    thread::spawn(move || {
        for mut s in tcp.incoming().flatten() {
            let mut n = [0; 2];
            s.read_exact(&mut n).unwrap();
            let mut b = vec![0; u16::from_be_bytes(n) as usize];
            s.read_exact(&mut b).unwrap();
            echo(&mut b);
            s.write_all(&n).unwrap();
            s.write_all(&b).unwrap();
        }
    });
    let base =
        std::env::temp_dir().join(format!("study-dns-test-{}-{}", std::process::id(), epoch()));
    let root = base.join("StudyAssistantPrototype/Desktop");
    fs::create_dir_all(&root).unwrap();
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let child = Command::new(env!("CARGO_BIN_EXE_study-browser-link"))
        .env("LOCALAPPDATA", &base)
        .args(["--dns-forward", &address.to_string(), &port.to_string()])
        .spawn()
        .unwrap();
    let _fixture = Fixture(base, child);
    let dest = ("127.0.0.1", port);
    let query = |name: &str| -> Option<RCODE> {
        let sock = UdpSocket::bind("127.0.0.1:0").ok()?;
        sock.set_read_timeout(Some(Duration::from_millis(250)))
            .ok()?;
        sock.send_to(&packet(name), dest).ok()?;
        let mut b = [0; 4096];
        let (n, _) = sock.recv_from(&mut b).ok()?;
        let p = Packet::parse(&b[..n]).ok()?;
        assert!(p.has_flags(PacketFlag::RESPONSE));
        Some(p.rcode())
    };
    let expect = |name: &str, rc| {
        let start = Instant::now();
        while query(name) != Some(rc) {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "{name} expected {rc:?}"
            );
            thread::sleep(Duration::from_millis(50));
        }
    };
    let write = |on, end: u64| {
        atomic(&root.join("study-profile-policy.json"),&serde_json::to_vec(&serde_json::json!({
        "device_dns":on,"end":end,"sites":["blocked.test"],"allowed_domains":["school.blocked.test"],"temporary_links":["https://blocked.test/lecture"]
    })).unwrap()).unwrap()
    };
    let lock = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(root.join("study-profile-session.lock"))
        .unwrap();
    write(false, epoch() + 300);
    expect("blocked.test", RCODE::NoError);
    write(true, epoch() + 300);
    expect("x.bLoCkEd.test", RCODE::NameError);
    expect("blocked.test", RCODE::NameError);
    expect("school.blocked.test", RCODE::NoError);
    expect("x.school.blocked.test", RCODE::NoError);
    expect("unblocked.test", RCODE::NoError);
    for (name, code) in [
        ("blocked.test", RCODE::NameError),
        ("school.blocked.test", RCODE::NoError),
    ] {
        let mut stream = TcpStream::connect(dest).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let b = packet(name);
        stream.write_all(&(b.len() as u16).to_be_bytes()).unwrap();
        stream.write_all(&b).unwrap();
        let mut len = [0; 2];
        stream.read_exact(&mut len).unwrap();
        let mut out = vec![0; u16::from_be_bytes(len) as usize];
        stream.read_exact(&mut out).unwrap();
        assert_eq!(Packet::parse(&out).unwrap().rcode(), code);
    }
    write(true, epoch() - 1);
    expect("blocked.test", RCODE::NoError);
    write(true, epoch() + 300);
    expect("blocked.test", RCODE::NameError);
    drop(lock);
    expect("blocked.test", RCODE::NoError);
}
