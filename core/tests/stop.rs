//! Starts a real program that listens on a port, then finds and stops it.
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

/// Not a test of its own: the test below runs this binary again to act as the server.
#[test]
#[ignore]
fn helper_server() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    println!("\nPORT={}", listener.local_addr().unwrap().port());
    std::thread::sleep(std::time::Duration::from_secs(60));
}

#[test]
fn stops_only_the_process_it_was_shown() {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["helper_server", "--ignored", "--exact", "--nocapture"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let port: u16 = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .find_map(|l| l.unwrap().strip_prefix("PORT=").map(|p| p.parse().unwrap()))
        .unwrap();

    let mut scanner = portlens::Scanner::default();
    let entry = scanner.scan().unwrap().into_iter().find(|e| e.port == port && e.pid == child.id()).unwrap();
    assert!(!entry.exposed && !entry.protected);
    assert_eq!(entry.project.as_deref(), Some("core"));

    // Same pid, different start time: a reused pid must never be stopped.
    assert!(scanner.stop(port, entry.pid, entry.started + 1).is_err());
    assert!(child.try_wait().unwrap().is_none());

    scanner.stop(port, entry.pid, entry.started).unwrap();
    child.wait().unwrap();
    assert!(!scanner.scan().unwrap().iter().any(|e| e.port == port));
}
