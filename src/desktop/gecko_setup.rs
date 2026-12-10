use serde_json::{Value, json};
use std::{
    fs,
    io::{self, BufReader, Read, Write},
    net::{Ipv4Addr, TcpStream},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

// Firefox publishes the port for this launch inside the dedicated study profile.
// Close the loopback listener before installing our bundled add-on.
pub fn load(profile: PathBuf, extension: PathBuf, since: std::time::SystemTime) -> io::Result<()> {
    let port_path = profile.join("MarionetteActivePort");
    let deadline = Instant::now() + Duration::from_secs(30);
    let socket = loop {
        if let Some(port) = fresh_port(&port_path, since) {
            if let Ok(s) = TcpStream::connect_timeout(
                &(Ipv4Addr::LOCALHOST, port).into(),
                Duration::from_millis(300),
            ) {
                break s;
            }
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Browser setup timed out",
            ));
        }
        thread::sleep(Duration::from_millis(100));
    };
    socket.set_read_timeout(Some(Duration::from_secs(12)))?;
    socket.set_write_timeout(Some(Duration::from_secs(4)))?;
    let mut connection = BufReader::new(socket);
    let hello = read_packet(&mut connection)?;
    if hello["marionetteProtocol"] != 3 {
        return Err(io::Error::other("Unsupported Firefox setup protocol"));
    }
    call(
        &mut connection,
        1,
        "WebDriver:NewSession",
        json!({"capabilities":{"alwaysMatch":{}}}),
    )?;
    call(
        &mut connection,
        2,
        "Marionette:AcceptConnections",
        json!({"value":false}),
    )?;
    let result = call(
        &mut connection,
        3,
        "Addon:Install",
        json!({"path":extension,"temporary":extension.is_dir()}),
    );
    let _ = call(&mut connection, 4, "WebDriver:DeleteSession", json!({}));
    result
}
fn fresh_port(file: &Path, since: std::time::SystemTime) -> Option<u16> {
    if fs::metadata(file).ok()?.modified().ok()? < since {
        return None;
    }
    fs::read_to_string(file).ok()?.trim().parse().ok()
}
fn read_packet(stream: &mut BufReader<TcpStream>) -> io::Result<Value> {
    let mut len = 0usize;
    for _ in 0..8 {
        let mut byte = [0];
        stream.read_exact(&mut byte)?;
        if byte[0] == b':' && len > 0 && len <= 1024 * 1024 {
            let mut bytes = vec![0; len];
            stream.read_exact(&mut bytes)?;
            return Ok(serde_json::from_slice(&bytes)?);
        }
        if !byte[0].is_ascii_digit() {
            break;
        }
        len = len * 10 + (byte[0] - b'0') as usize;
    }
    Err(io::Error::other("Invalid Firefox setup response"))
}
fn call(stream: &mut BufReader<TcpStream>, id: u32, name: &str, params: Value) -> io::Result<()> {
    let request = serde_json::to_vec(&json!([0, id, name, params]))?;
    let writer = stream.get_mut();
    write!(writer, "{}:", request.len())?;
    writer.write_all(&request)?;
    let reply = read_packet(stream)?;
    if reply[0] != 1 || reply[1] != id || !reply[2].is_null() {
        return Err(io::Error::other(format!(
            "Firefox declined {name}: {}",
            reply[2]["error"]
        )));
    }
    Ok(())
}
