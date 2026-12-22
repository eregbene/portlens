//! Finds listening TCP ports, the process behind each one, and the project it was started from.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use netstat2::{get_sockets_info, AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo, TcpState};
use serde::Serialize;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, Signal, System, UpdateKind};

#[derive(Clone, Debug, Serialize)]
pub struct PortEntry {
    pub port: u16,
    pub pid: u32,
    pub name: String,
    pub project: Option<String>,
    pub project_dir: Option<PathBuf>,
    pub command: String,
    pub addresses: Vec<String>,
    /// Bound to more than loopback, so other devices may be able to reach it.
    pub exposed: bool,
    /// Unix seconds. With the pid, this identifies a process even after the pid is reused.
    pub started: u64,
    pub memory: u64,
    /// Part of the operating system, unreadable, or this app: never stopped.
    pub protected: bool,
}

pub struct Scanner {
    sys: System,
    home: Option<PathBuf>,
}

impl Default for Scanner {
    fn default() -> Self {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
        Self { sys: System::new().expect("this operating system is not supported"), home: home.map(PathBuf::from) }
    }
}

impl Scanner {
    pub fn scan(&mut self) -> Result<Vec<PortEntry>, String> {
        let mut found: BTreeMap<(u16, u32), BTreeSet<std::net::IpAddr>> = BTreeMap::new();
        let sockets = get_sockets_info(
            AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6,
            ProtocolFlags::TCP,
        )
        .map_err(|e| format!("Could not read the port list: {e}"))?;
        for socket in sockets {
            if let ProtocolSocketInfo::Tcp(tcp) = socket.protocol_socket_info {
                if tcp.state == TcpState::Listen {
                    for pid in socket.associated_pids {
                        found.entry((tcp.local_port, pid)).or_default().insert(tcp.local_addr);
                    }
                }
            }
        }

        let pids: Vec<Pid> =
            found.keys().map(|k| k.1).collect::<BTreeSet<_>>().into_iter().map(Pid::from_u32).collect();
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&pids),
            true,
            ProcessRefreshKind::nothing()
                .with_memory()
                .with_cwd(UpdateKind::OnlyIfNotSet)
                .with_cmd(UpdateKind::OnlyIfNotSet)
                .with_exe(UpdateKind::OnlyIfNotSet),
        );

        Ok(found
            .into_iter()
            .map(|((port, pid), addrs)| {
                let process = self.sys.process(Pid::from_u32(pid));
                let args: Vec<String> = process
                    .map(|p| p.cmd().iter().map(|a| a.to_string_lossy().into_owned()).collect())
                    .unwrap_or_default();
                let name = process
                    .map(|p| p.name().to_string_lossy().into_owned())
                    .unwrap_or_else(|| if pid == 4 { "System".into() } else { "Unknown".into() });
                let exe = process.and_then(|p| p.exe());
                let protected = is_protected(pid, &name, exe);
                let project = if protected {
                    None
                } else {
                    project_of(process.and_then(|p| p.cwd()), &args, self.home.as_deref())
                };
                PortEntry {
                    port,
                    pid,
                    protected,
                    project: project.as_ref().map(|p| p.0.clone()),
                    project_dir: project.map(|p| p.1),
                    command: args.join(" "),
                    exposed: addrs.iter().any(|a| !a.is_loopback()),
                    addresses: addrs.iter().map(|a| a.to_string()).collect(),
                    started: process.map_or(0, |p| p.start_time()),
                    memory: process.map_or(0, |p| p.memory()),
                    name,
                }
            })
            .collect())
    }

    /// Stops the process only if it is still the same one the user was shown.
    pub fn stop(&mut self, port: u16, pid: u32, started: u64) -> Result<(), String> {
        let is_target = |e: &PortEntry| e.port == port && e.pid == pid && e.started == started;
        let entry = self
            .scan()?
            .into_iter()
            .find(is_target)
            .ok_or_else(|| format!("Port {port} has changed since you looked. Nothing was stopped."))?;
        if entry.protected {
            return Err(format!("{} is protected, so it was not stopped.", entry.name));
        }
        let target = Pid::from_u32(pid);
        let process = self.sys.process(target).ok_or("The program has already closed.")?;

        // Ask politely where the OS supports it (Mac, Linux), then force. Windows can only force.
        if process.kill_with(Signal::Term) == Some(true) && self.wait_gone(&is_target, 3000)? {
            return Ok(());
        }
        let sent = self.sys.process(target).is_some_and(|p| p.start_time() == started && p.kill());
        if self.wait_gone(&is_target, 2000)? {
            Ok(())
        } else if sent {
            Err(format!("{} was told to stop but still holds port {port}.", entry.name))
        } else {
            Err(format!("Not allowed to stop {}. It may be running as administrator.", entry.name))
        }
    }

    fn wait_gone(&mut self, is_target: &dyn Fn(&PortEntry) -> bool, ms: u64) -> Result<bool, String> {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            if !self.scan()?.iter().any(is_target) {
                return Ok(true);
            }
            if Instant::now() >= end {
                return Ok(false);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn is_protected(pid: u32, name: &str, exe: Option<&Path>) -> bool {
    if pid <= 4 || pid == std::process::id() {
        return true;
    }
    // No readable path means it belongs to the system or another user.
    let Some(exe) = exe.filter(|e| !e.as_os_str().is_empty()) else { return true };
    if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let (exe, root) = (exe.to_string_lossy().to_lowercase(), root.to_lowercase());
        exe.starts_with(&format!("{root}\\")) || name.eq_ignore_ascii_case("explorer.exe")
    } else {
        ["/System/", "/sbin/", "/usr/sbin/", "/usr/libexec/", "/usr/lib/systemd/"]
            .iter()
            .any(|dir| exe.starts_with(dir))
    }
}

const MARKERS: [&str; 13] = [
    "package.json", "Cargo.toml", "pyproject.toml", "requirements.txt", "manage.py", "go.mod",
    "pom.xml", "build.gradle", "composer.json", "Gemfile", "deno.json", "mix.exs", ".git",
];

/// Tries the folder the program runs in, then any full paths on its command line.
fn project_of(cwd: Option<&Path>, args: &[String], home: Option<&Path>) -> Option<(String, PathBuf)> {
    let from_args = args.iter().skip(1).map(Path::new).filter(|p| p.is_absolute());
    cwd.into_iter().chain(from_args).find_map(|p| find_project(p, home))
}

fn find_project(start: &Path, home: Option<&Path>) -> Option<(String, PathBuf)> {
    // A tool inside node_modules belongs to the project above it.
    let outside: PathBuf =
        start.components().take_while(|c| c.as_os_str() != "node_modules").collect();
    for dir in outside.ancestors() {
        // Dotfile repos in the home folder or drive root are not the project.
        if dir.parent().is_none() || Some(dir) == home {
            return None;
        }
        if MARKERS.iter().any(|m| dir.join(m).exists()) {
            let name = package_name(dir)
                .or_else(|| dir.file_name().map(|n| n.to_string_lossy().into_owned()))?;
            return Some((name, dir.to_path_buf()));
        }
    }
    None
}

fn package_name(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("package.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let name = json.get("name")?.as_str()?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_project_not_the_tool() {
        let home = std::env::temp_dir().join(format!("portlens-test-{}", std::process::id()));
        let shop = home.join("my-shop");
        let vite = shop.join("node_modules").join("vite");
        let api = home.join("api").join("src");
        std::fs::create_dir_all(&vite).unwrap();
        std::fs::create_dir_all(&api).unwrap();
        std::fs::write(home.join("package.json"), r#"{"name":"home"}"#).unwrap();
        std::fs::write(shop.join("package.json"), r#"{"name":"shop-web"}"#).unwrap();
        std::fs::write(vite.join("package.json"), r#"{"name":"vite"}"#).unwrap();
        std::fs::write(home.join("api").join("go.mod"), "module x").unwrap();
        let name = |p: &Path| find_project(p, Some(&home)).map(|x| x.0);

        assert_eq!(name(&vite).as_deref(), Some("shop-web"));
        assert_eq!(name(&api).as_deref(), Some("api"));
        assert_eq!(name(&home), None);
        let args = ["node".to_string(), vite.join("bin.js").to_string_lossy().into_owned()];
        assert_eq!(project_of(Some(&home), &args, Some(&home)).unwrap().0, "shop-web");
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn protects_system_and_unreadable_programs() {
        assert!(is_protected(4, "System", None));
        assert!(is_protected(9999, "mystery", None));
        assert!(is_protected(std::process::id(), "portlens", Some(Path::new("/x/portlens"))));
        #[cfg(windows)]
        {
            assert!(is_protected(9999, "svchost.exe", Some(Path::new(r"c:\windows\System32\svchost.exe"))));
            assert!(!is_protected(9999, "node.exe", Some(Path::new(r"C:\WindowsApps2\node.exe"))));
        }
    }
}
