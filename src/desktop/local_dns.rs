use simple_dns::{OPCODE, Packet, PacketFlag, RCODE};
use std::{
    collections::HashSet,
    fs,
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream, UdpSocket},
    os::windows::fs::OpenOptionsExt,
    path::PathBuf,
    sync::{Arc, RwLock, mpsc},
    thread,
    time::Duration,
};
use study_window_host::study_browser::{Policy, epoch};

#[derive(Default)]
struct Rules {
    end: u64,
    blocked: HashSet<String>,
    allowed: HashSet<String>,
}
impl Rules {
    fn denies(&self, mut name: &str) -> bool {
        if self.end <= epoch() {
            return false;
        }
        loop {
            if self.allowed.contains(name) {
                return false;
            }
            if self.blocked.contains(name) {
                return true;
            }
            let Some((_, parent)) = name.split_once('.') else {
                return false;
            };
            name = parent;
        }
    }
}
type Shared = Arc<RwLock<Rules>>;
fn watch(root: PathBuf, rules: Shared) {
    let mut file = super::JsonFile::<Policy>::default();
    let path = root.join("study-profile-policy.json");
    let mut active_before = false;
    loop {
        let alive = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(root.join("study-profile-session.lock"))
            .err()
            .and_then(|e| e.raw_os_error())
            == Some(32);
        let changed = alive && file.refresh(&path);
        let p = &file.value;
        let active = alive && p.device_dns && p.end > epoch();
        if active != active_before || (active && changed) {
            *rules.write().unwrap() = if active {
                Rules {
                    end: p.end,
                    blocked: p.sites.iter().cloned().collect(),
                    allowed: p.allowed_domains.iter().cloned().collect(),
                }
            } else {
                Rules::default()
            };
        }
        active_before = active;
        thread::sleep(Duration::from_millis(250));
    }
}
const TIMEOUT: Duration = Duration::from_secs(3);
fn frame_read(s: &mut TcpStream) -> io::Result<Vec<u8>> {
    let mut n = [0; 2];
    s.read_exact(&mut n)?;
    let mut data = vec![0; u16::from_be_bytes(n) as usize];
    s.read_exact(&mut data)?;
    Ok(data)
}
fn frame_write(s: &mut TcpStream, b: &[u8]) -> io::Result<()> {
    s.write_all(&(b.len() as u16).to_be_bytes())?;
    s.write_all(b)
}
fn forward(b: &[u8], upstream: SocketAddr, tcp: bool) -> io::Result<Vec<u8>> {
    if tcp {
        let mut s = TcpStream::connect_timeout(&upstream, TIMEOUT)?;
        s.set_read_timeout(Some(TIMEOUT))?;
        s.set_write_timeout(Some(TIMEOUT))?;
        frame_write(&mut s, b)?;
        frame_read(&mut s)
    } else {
        let s = UdpSocket::bind(if upstream.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        })?;
        s.connect(upstream)?;
        s.set_read_timeout(Some(TIMEOUT))?;
        s.send(b)?;
        let mut out = vec![0; 65535];
        let n = s.recv(&mut out)?;
        out.truncate(n);
        Ok(out)
    }
}
fn answer(b: &[u8], upstream: SocketAddr, tcp: bool, rules: &Shared) -> Option<Vec<u8>> {
    if b.len() < 17
        || b[4..10] != [0, 1, 0, 0, 0, 0]
        || usize::from(u16::from_be_bytes([b[10], b[11]])) > b.len() / 11
    {
        return None;
    }
    let p = Packet::parse(b).ok()?;
    if p.has_flags(PacketFlag::RESPONSE)
        || p.opcode() != OPCODE::StandardQuery
        || p.questions.len() != 1
    {
        return None;
    }
    let name = p.questions[0].qname.to_string().to_ascii_lowercase();
    let denied = rules.read().ok()?.denies(name.trim_end_matches('.'));
    let mut reply = Packet::new_reply(p.id());
    reply.set_flags(PacketFlag::RECURSION_AVAILABLE);
    if p.has_flags(PacketFlag::RECURSION_DESIRED) {
        reply.set_flags(PacketFlag::RECURSION_DESIRED);
    }
    // Reserved test name with a zero-TTL answer for the Windows DNS route check.
    if name == "resolver.study-wizard.test" {
        if p.questions[0].qtype == simple_dns::QTYPE::TYPE(simple_dns::TYPE::A) {
            reply.answers.push(simple_dns::ResourceRecord::new(
                p.questions[0].qname.clone(),
                simple_dns::CLASS::IN,
                0,
                simple_dns::rdata::RData::A(std::net::Ipv4Addr::new(127, 83, 68, 1).into()),
            ));
        }
        reply.questions = p.questions;
        return reply.build_bytes_vec().ok();
    }
    if !denied {
        if let Ok(out) = forward(b, upstream, tcp) {
            if out.len() >= 12 && out[..2] == b[..2] && out[2] & 128 != 0 {
                return Some(out);
            }
        }
    }
    reply.questions = p.questions;
    *reply.rcode_mut() = if denied {
        RCODE::NameError
    } else {
        RCODE::ServerFailure
    };
    reply.build_bytes_vec().ok()
}
enum Job {
    Udp(Vec<u8>, SocketAddr),
    Tcp(TcpStream),
}
pub fn run(upstream: SocketAddr, port: u16, root: PathBuf) -> io::Result<()> {
    if upstream.ip().is_unspecified()
        || upstream.port() == 0
        || (upstream.ip().is_loopback() && upstream.port() == port)
    {
        return Err(io::Error::other(
            "Choose a DNS upstream other than the local listener",
        ));
    }
    let udp = Arc::new(UdpSocket::bind((std::net::Ipv4Addr::LOCALHOST, port))?);
    let tcp = TcpListener::bind(udp.local_addr()?)?;
    let rules = Shared::default();
    let shared = rules.clone();
    thread::spawn(move || watch(root, shared));
    let (tx, rx) = mpsc::sync_channel(128);
    let rx = Arc::new(std::sync::Mutex::new(rx));
    for _ in 0..12 {
        let (rx, udp, rules) = (rx.clone(), udp.clone(), rules.clone());
        thread::spawn(move || {
            loop {
                let next = rx.lock().unwrap().recv();
                match next {
                    Ok(Job::Udp(b, peer)) => {
                        if let Some(out) = answer(&b, upstream, false, &rules) {
                            let _ = udp.send_to(&out, peer);
                        }
                    }
                    Ok(Job::Tcp(mut s)) => {
                        let _ = s.set_read_timeout(Some(TIMEOUT));
                        let _ = s.set_write_timeout(Some(TIMEOUT));
                        if let Ok(b) = frame_read(&mut s) {
                            if let Some(out) = answer(&b, upstream, true, &rules) {
                                let _ = frame_write(&mut s, &out);
                            }
                        }
                    }
                    Err(_) => return,
                }
            }
        });
    }
    let tcp_tx = tx.clone();
    thread::spawn(move || {
        for s in tcp.incoming().flatten() {
            let _ = tcp_tx.try_send(Job::Tcp(s));
        }
    });
    eprintln!(
        "Wizard DNS listening on {}, forwarding to {upstream}",
        udp.local_addr()?
    );
    let mut buf = vec![0; 65535];
    loop {
        let (n, peer) = udp.recv_from(&mut buf)?;
        let _ = tx.try_send(Job::Udp(buf[..n].to_vec(), peer));
    }
}
