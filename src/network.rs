//! Explicit local administration. Neighbor inspection only reads the existing cache.
use std::{
    io::Read,
    net::Ipv4Addr,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(4);
const OUTPUT_LIMIT: usize = 32 * 1024;

fn valid_interface(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 15
        && value != "."
        && value != ".."
        && !value.starts_with('-')
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-.".contains(&byte))
}

fn parse_mac(value: &str) -> Option<[u8; 6]> {
    if value.len() != 17 {
        return None;
    }
    let mut bytes = [0; 6];
    for (index, part) in value.split(':').enumerate() {
        if index >= bytes.len() || part.len() != 2 || !part.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        bytes[index] = u8::from_str_radix(part, 16).ok()?;
    }
    Some(bytes)
}

/// A complete six-octet, nonzero unicast address, entered manually by the user.
pub fn valid_mac(value: &str) -> bool {
    parse_mac(value).is_some_and(|bytes| bytes[0] & 1 == 0 && bytes != [0; 6])
}

fn valid_uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| {
            if [8, 13, 18, 23].contains(&index) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
        && value.bytes().any(|byte| byte != b'0' && byte != b'-')
}

fn capture(reader: impl Read + Send + 'static) -> Receiver<Result<Vec<u8>, String>> {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = reader
            .take((OUTPUT_LIMIT + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| "Falha ao ler a saída do comando.".to_owned())
            .and_then(|_| {
                if bytes.len() > OUTPUT_LIMIT {
                    Err("Saída do comando excedeu o limite.".to_owned())
                } else {
                    Ok(bytes)
                }
            });
        let _ = send.send(result);
    });
    receive
}

fn receive_output(
    receiver: Receiver<Result<Vec<u8>, String>>,
    deadline: Instant,
) -> Result<String, String> {
    let bytes = receiver
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|_| "Tempo limite ao ler a saída do comando.".to_owned())??;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

// Arguments are never interpreted by a shell. Both pipes and elapsed time are bounded.
fn command(program: &str, args: &[&str]) -> Result<String, String> {
    let deadline = Instant::now() + TIMEOUT;
    let mut child = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| format!("Não foi possível iniciar {program}. Verifique se está instalado."))?;
    let stdout = capture(child.stdout.take().expect("stdout piped"));
    let stderr = capture(child.stderr.take().expect("stderr piped"));
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(15)),
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(if result.is_err() {
                    format!("Falha ao acompanhar {program}.")
                } else {
                    format!("{program} excedeu o limite de 4 segundos.")
                });
            }
        }
    };
    let output = receive_output(stdout, deadline)?;
    let error = receive_output(stderr, deadline)?;
    if status.success() {
        Ok(output)
    } else {
        let detail: String = error
            .chars()
            .filter(|ch| !ch.is_control() || *ch == '\n')
            .take(500)
            .collect();
        if detail.trim().is_empty() {
            Err(format!("{program} falhou ({status})."))
        } else {
            Err(format!("{program}: {}", detail.trim()))
        }
    }
}

fn neighbors(output: &str) -> String {
    let mut rows = Vec::new();
    for line in output.lines().take(512) {
        let parts: Vec<_> = line.split_whitespace().collect();
        let Some(ip) = parts
            .first()
            .and_then(|value| value.parse::<Ipv4Addr>().ok())
        else {
            continue;
        };
        let mac = parts
            .windows(2)
            .find(|pair| pair[0] == "lladdr")
            .map(|pair| pair[1])
            .filter(|value| valid_mac(value))
            .map(str::to_ascii_uppercase)
            .unwrap_or_else(|| "—".to_owned());
        let state = parts
            .iter()
            .copied()
            .find(|part| {
                matches!(
                    *part,
                    "INCOMPLETE"
                        | "REACHABLE"
                        | "STALE"
                        | "DELAY"
                        | "PROBE"
                        | "FAILED"
                        | "NOARP"
                        | "PERMANENT"
                        | "NONE"
                )
            })
            .unwrap_or("DESCONHECIDO");
        rows.push(format!("{ip} | {mac} | {state}"));
    }
    if rows.is_empty() {
        "Nenhum vizinho IPv4 no cache local. Nenhuma varredura foi realizada.".to_owned()
    } else {
        format!("IP | MAC | ESTADO\n{}", rows.join("\n"))
    }
}

/// Reads only entries already present in the selected interface's IPv4 neighbor cache.
pub fn inspect(iface: &str) -> String {
    if !valid_interface(iface) {
        return "Interface inválida.".to_owned();
    }
    match command("ip", &["-4", "neigh", "show", "dev", iface]) {
        Ok(output) => neighbors(&output),
        Err(error) => format!("Consulta de vizinhos indisponível: {error}"),
    }
}

/// Changes only the active Ethernet connection's manually supplied MAC, then reactivates it.
/// NetworkManager handles existing authorization; this never asks for or elevates privileges.
pub fn change_mac(iface: &str, mac: &str) -> Result<String, String> {
    if !valid_interface(iface) {
        return Err("Interface inválida.".to_owned());
    }
    if !valid_mac(mac) {
        return Err("Informe um MAC unicast válido no formato 02:00:00:00:00:01.".to_owned());
    }
    let mac = mac.to_ascii_uppercase();
    apply_mac(iface, &mac)?;
    Ok(format!(
        "MAC {mac} configurado e conexão reativada em {iface}."
    ))
}

/// Restores the permanent hardware address through the same active connection.
pub fn reset_mac(iface: &str) -> Result<String, String> {
    if !valid_interface(iface) {
        return Err("Interface inválida.".to_owned());
    }
    apply_mac(iface, "permanent")?;
    Ok(format!(
        "MAC permanente configurado e conexão reativada em {iface}."
    ))
}

fn apply_mac(iface: &str, mac: &str) -> Result<(), String> {
    let output = command(
        "nmcli",
        &[
            "--wait",
            "3",
            "--terse",
            "--get-values",
            "GENERAL.CON-UUID",
            "device",
            "show",
            iface,
        ],
    )?;
    let uuid = output.trim();
    if !valid_uuid(uuid) {
        return Err(
            "A interface não possui uma conexão ativa válida no NetworkManager.".to_owned(),
        );
    }
    let connection_type = command(
        "nmcli",
        &[
            "--wait",
            "3",
            "--terse",
            "--get-values",
            "connection.type",
            "connection",
            "show",
            "uuid",
            uuid,
        ],
    )?;
    if connection_type.trim() != "802-3-ethernet" {
        return Err(
            "A alteração está disponível somente para uma conexão Ethernet ativa.".to_owned(),
        );
    }
    command(
        "nmcli",
        &[
            "--wait",
            "3",
            "connection",
            "modify",
            "uuid",
            uuid,
            "802-3-ethernet.cloned-mac-address",
            mac,
        ],
    )?;
    command(
        "nmcli",
        &[
            "--wait",
            "3",
            "connection",
            "up",
            "uuid",
            uuid,
            "ifname",
            iface,
        ],
    )
    .map_err(|error| format!("O MAC foi salvo no perfil, mas a reativação falhou: {error}"))?;
    Ok(())
}

#[cfg(test)]
pub fn demo_neighbors() -> String {
    format!(
        "DEMONSTRAÇÃO · dados fictícios\n{}",
        neighbors("192.0.2.10 lladdr 02:00:00:00:00:10 REACHABLE\n198.51.100.20 lladdr 02:00:00:00:00:20 STALE\n203.0.113.30 INCOMPLETE")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_complete_nonzero_unicast_macs() {
        assert!(valid_mac("02:ab:CD:12:34:56"));
        assert!(valid_mac("00:11:22:33:44:55"));
        for value in [
            "",
            "00:00:00:00:00:00",
            "FF:FF:FF:FF:FF:FF",
            "01:00:5e:00:00:01",
            "02-00-00-00-00-01",
            "02:00:00:00:00:0G",
            "02:00:00:00:00",
            "02:00:00:00:00:01\n",
            "é2:00:00:00:00:01",
        ] {
            assert!(!valid_mac(value), "accepted {value:?}");
        }
    }

    #[test]
    fn validates_interfaces_before_using_command_arguments() {
        for value in ["eth0", "enp2s0", "eth0.100", "br_test-1"] {
            assert!(valid_interface(value));
        }
        for value in [
            "",
            ".",
            "..",
            "-eth0",
            "../eth0",
            "eth0;id",
            "eth0\n",
            "long-interface-name",
            "eth 0",
        ] {
            assert!(!valid_interface(value));
        }
    }

    #[test]
    fn uuid_must_be_one_complete_identifier() {
        assert!(valid_uuid("00000000-0000-4000-8000-000000000001"));
        for value in [
            "--",
            "00000000-0000-0000-0000-000000000000",
            "00000000-0000-4000-8000-000000000001\nextra",
            "000000000000-4000-8000-000000000001",
        ] {
            assert!(!valid_uuid(value));
        }
    }

    #[test]
    fn formats_only_valid_neighbor_fields_and_preserves_incomplete_entries() {
        let result = neighbors("192.0.2.1 dev eth0 lladdr 02:aa:bb:cc:dd:01 router REACHABLE\n192.0.2.2 INCOMPLETE\n192.0.2.3 lladdr invalid FAILED\nnot-an-ip lladdr 02:00:00:00:00:01 STALE\n203.0.113.4 lladdr 02:00:00:00:00:04 injected");
        assert!(result.contains("192.0.2.1 | 02:AA:BB:CC:DD:01 | REACHABLE"));
        assert!(result.contains("192.0.2.2 | — | INCOMPLETE"));
        assert!(result.contains("192.0.2.3 | — | FAILED"));
        assert!(result.contains("203.0.113.4 | 02:00:00:00:00:04 | DESCONHECIDO"));
        assert!(!result.contains("not-an-ip"));
        assert!(!result.contains("injected"));
    }

    #[test]
    fn empty_cache_and_demo_are_explicit() {
        assert!(neighbors("").contains("Nenhuma varredura"));
        let demo = demo_neighbors();
        for text in [
            "DEMONSTRAÇÃO",
            "192.0.2.10",
            "198.51.100.20",
            "203.0.113.30",
        ] {
            assert!(demo.contains(text));
        }
    }

    #[test]
    fn output_capture_is_bounded() {
        let receiver = capture(std::io::Cursor::new(vec![b'x'; OUTPUT_LIMIT + 1]));
        assert!(receive_output(receiver, Instant::now() + TIMEOUT).is_err());
    }
}
