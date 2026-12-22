use portlens::Scanner;

const HELP: &str = "portlens              list the ports in use
portlens 3000         show what is using port 3000
portlens stop 3000    stop it
Add --all to include system programs, or --json for scripts.";

fn main() {
    if let Err(message) = run() {
        eprintln!("{message}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let (mut all, mut json, mut stop, mut port) = (false, false, false, None);
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--all" => all = true,
            "--json" => json = true,
            "stop" => stop = true,
            "-h" | "--help" => return Ok(println!("{HELP}")),
            other => port = Some(other.parse::<u16>().map_err(|_| format!("Unknown option: {other}\n\n{HELP}"))?),
        }
    }
    let mut scanner = Scanner::default();
    let mut entries = scanner.scan()?;
    entries.retain(|e| port.map_or(all || !e.protected, |p| e.port == p));

    if stop {
        let port = port.ok_or("Say which port, for example: portlens stop 3000")?;
        if entries.is_empty() {
            return Err(format!("Nothing is using port {port}."));
        }
        for e in entries {
            scanner.stop(e.port, e.pid, e.started)?;
            println!("Stopped {} (pid {}). Port {port} is free.", e.name, e.pid);
        }
    } else if json {
        println!("{}", serde_json::to_string_pretty(&entries).map_err(|e| e.to_string())?);
    } else if entries.is_empty() {
        println!("Nothing found.");
    } else {
        println!("{:<7}{:<28}{:<28}{}", "PORT", "PROJECT", "PROGRAM", "PID");
        for e in entries {
            println!("{:<7}{:<28}{:<28}{}", e.port, e.project.as_deref().unwrap_or("-"), e.name, e.pid);
        }
    }
    Ok(())
}
