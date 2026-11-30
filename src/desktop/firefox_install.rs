use std::{
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const FIREFOX_DOWNLOAD: &str =
    "https://download.mozilla.org/?product=firefox-latest-ssl&os=osx&lang=en-US";
const MOZILLA_SIGNATURE: &str = "=anchor apple generic and identifier \"org.mozilla.firefox\" and certificate leaf[subject.OU] = \"43AQ936H96\" and certificate leaf[field.1.2.840.113635.100.6.1.13] exists";

fn run(command: &mut Command, message: &str) -> io::Result<()> {
    if command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?
        .success()
    {
        Ok(())
    } else {
        Err(io::Error::other(message))
    }
}

struct Staging {
    dir: PathBuf,
    mount: Option<PathBuf>,
}

impl Drop for Staging {
    fn drop(&mut self) {
        if let Some(mount) = &self.mount {
            if run(
                Command::new("/usr/bin/hdiutil").arg("detach").arg(mount),
                "Could not eject the installer.",
            )
            .is_err()
            {
                // Leave the staging directory alone while the image is mounted.
                return;
            }
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

pub fn install(applications: &Path) -> io::Result<PathBuf> {
    let destination = applications.join("Firefox.app");
    if destination.symlink_metadata().is_ok() {
        return Err(io::Error::other(
            "Firefox.app already exists in your Applications folder.",
        ));
    }
    fs::create_dir_all(applications)?;
    let temp = Command::new("/usr/bin/mktemp")
        .arg("-d")
        .arg(applications.join(".study-firefox.XXXXXXXX"))
        .output()?;
    if !temp.status.success() {
        return Err(io::Error::other("Could not prepare the Firefox installer."));
    }
    let dir = std::ffi::OsStr::from_bytes(temp.stdout.strip_suffix(b"\n").unwrap_or(&temp.stdout));
    let mut staging = Staging {
        dir: dir.into(),
        mount: None,
    };
    let image = staging.dir.join("Firefox.dmg");
    run(
        Command::new("/usr/bin/curl")
            .args([
                "--disable",
                "--fail",
                "--silent",
                "--location",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--max-time",
                "600",
                "--output",
            ])
            .arg(&image)
            .arg(FIREFOX_DOWNLOAD),
        "Could not download Firefox from Mozilla. Check your connection and try again.",
    )?;

    let mount = staging.dir.join("image");
    fs::create_dir(&mount)?;
    run(
        Command::new("/usr/bin/hdiutil")
            .args([
                "attach",
                "-readonly",
                "-nobrowse",
                "-noautoopen",
                "-mountpoint",
            ])
            .arg(&mount)
            .arg(&image),
        "Could not open the Firefox installer.",
    )?;
    let source = mount.join("Firefox.app");
    staging.mount = Some(mount);
    let prepared = staging.dir.join("Firefox.app");
    run(
        Command::new("/usr/bin/ditto").arg(&source).arg(&prepared),
        "Could not copy Firefox.",
    )?;
    run(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(&prepared),
        "Could not verify the Firefox application bundle.",
    )?;
    run(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "-R", MOZILLA_SIGNATURE])
            .arg(&prepared),
        "Could not verify Mozilla’s signature on Firefox.",
    )?;
    run(
        Command::new("/usr/sbin/spctl")
            .args(["--assess", "--type", "execute"])
            .arg(&prepared),
        "macOS could not verify Firefox for installation.",
    )?;
    if destination.symlink_metadata().is_ok() {
        return Err(io::Error::other(
            "Firefox.app already exists in your Applications folder.",
        ));
    }
    fs::rename(prepared, &destination)?;
    Ok(destination.join("Contents/MacOS/firefox"))
}
