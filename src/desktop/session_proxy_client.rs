use std::{
    io::{self, BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
};
use study_window_host::study_browser::Policy;
pub struct Client {
    send: mpsc::Sender<Option<Policy>>,
}
impl Client {
    pub fn new(report: impl Fn(u64, Result<(), String>) + Send + 'static) -> Self {
        let (send, rx) = mpsc::channel::<Option<Policy>>();
        thread::spawn(move || {
            let open = || -> io::Result<std::process::Child> {
                Command::new(std::env::current_exe()?.with_file_name("study-browser-link.exe"))
                    .arg("--session-websites")
                    .creation_flags(0x08000000)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
            };
            // An interrupted shutdown can leave a lease behind. An empty run restores it.
            if let Ok(mut c) = open() {
                drop(c.stdin.take());
                let _ = c.wait();
            }
            let mut process = None;
            let mut id = 0;
            loop {
                let update = match rx.recv_timeout(std::time::Duration::from_millis(500)) {
                    Ok(update) => update,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if let Some((c, _, _)) = process.as_mut() {
                            let c: &mut std::process::Child = c;
                            if c.try_wait().ok().flatten().is_some() {
                                process = None;
                                if let Ok(mut restore) = open() {
                                    drop(restore.stdin.take());
                                    let _ = restore.wait();
                                }
                                report(id, Err("The website filter stopped unexpectedly.".into()));
                            }
                        }
                        continue;
                    }
                };
                if let Some(policy) = update {
                    id = policy.session_id;
                    let result = (|| -> io::Result<()> {
                        if process.is_none() {
                            let mut c = open()?;
                            let input = c.stdin.take().unwrap();
                            let output = BufReader::new(c.stdout.take().unwrap());
                            process = Some((c, input, output));
                        }
                        let (_, input, output) = process.as_mut().unwrap();
                        serde_json::to_writer(&mut *input, &policy)?;
                        input.write_all(b"\n")?;
                        input.flush()?;
                        let mut status = String::new();
                        output.read_line(&mut status)?;
                        if status.trim() == "ready" {
                            Ok(())
                        } else {
                            Err(io::Error::other(
                                status
                                    .trim()
                                    .strip_prefix("error ")
                                    .unwrap_or("The website filter did not start.")
                                    .to_string(),
                            ))
                        }
                    })();
                    let failed = result.is_err();
                    report(policy.session_id, result.map_err(|e| e.to_string()));
                    if !failed {
                        continue;
                    }
                }
                if let Some((mut c, input, _output)) = process.take() {
                    drop(input);
                    let _ = c.wait();
                }
            }
        });
        Self { send }
    }
    pub fn update(&self, policy: Option<Policy>) {
        let _ = self.send.send(policy);
    }
}
