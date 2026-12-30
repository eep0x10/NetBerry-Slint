//! Passive EAPOL/MACsec header observer. Writes event names only.
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    ffi::CString,
    fs, io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
fn valid_iface(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 15
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
        && !s.starts_with('-')
        && s != "."
        && s != ".."
}
pub fn event(f: &[u8]) -> Option<&'static str> {
    if f.len() < 14 {
        return None;
    }
    let mut kind = u16::from_be_bytes([f[12], f[13]]);
    let mut at = 14;
    while [0x8100, 0x88a8].contains(&kind) {
        if f.len() < at + 4 {
            return None;
        }
        kind = u16::from_be_bytes([f[at + 2], f[at + 3]]);
        at += 4;
    }
    if kind == 0x88e5 {
        return Some("macsec_frame");
    }
    if kind != 0x888e || f.len() < at + 4 {
        return None;
    }
    match f[at + 1] {
        5 => Some("mka"),
        0 => {
            if f.len() < at + 8 {
                return Some("eapol");
            }
            match f[at + 4] {
                3 => Some("eap_success"),
                1 if f.len() >= at + 9 => Some(if f[at + 8] == 13 {
                    "eap_tls"
                } else {
                    "eap_request"
                }),
                _ => Some("eapol"),
            }
        }
        _ => Some("eapol"),
    }
}
fn read(s: &str) -> String {
    fs::read_to_string(s).unwrap_or_default().trim().into()
}
fn identity(iface: &str) -> Value {
    let base = format!("/sys/class/net/{iface}");
    json!({"carrier":read(&format!("{base}/carrier")),"carrier_changes":read(&format!("{base}/carrier_changes")),"ifindex":read(&format!("{base}/ifindex")),"mac":read(&format!("{base}/address"))})
}
pub fn reset(layer: &str, iface: &str) -> Result<(), String> {
    if !valid_iface(iface) || !["dot1x", "macsec"].contains(&layer) {
        return Err("Camada ou interface inválida".into());
    }
    #[cfg(target_os = "linux")]
    if unsafe { libc::geteuid() } != 0 {
        return Err("Autorize o reset local com sudo.".into());
    }
    let file = format!("/run/netberry/auth-reset-{iface}.json");
    fs::write(file, serde_json::to_vec(&json!({"layer":layer})).unwrap()).map_err(|e| e.to_string())
}
#[cfg(target_os = "linux")]
pub fn run(iface: &str) -> Result<(), String> {
    if !valid_iface(iface) {
        return Err("Interface inválida".into());
    }
    let c = CString::new(iface).map_err(|_| "Interface inválida")?;
    let index = unsafe { libc::if_nametoindex(c.as_ptr()) };
    if index == 0 {
        return Err(format!("Interface {iface} não existe"));
    }
    let raw = unsafe { libc::socket(libc::AF_PACKET, libc::SOCK_RAW, (0x0003u16.to_be()) as i32) };
    if raw < 0 {
        return Err(format!(
            "Abra o observador com CAP_NET_RAW ou sudo: {}",
            io::Error::last_os_error()
        ));
    }
    let socket = unsafe { OwnedFd::from_raw_fd(raw) };
    let mut addr: libc::sockaddr_ll = unsafe { std::mem::zeroed() };
    addr.sll_family = libc::AF_PACKET as u16;
    addr.sll_protocol = 0x0003u16.to_be();
    addr.sll_ifindex = index as i32;
    let timeout = libc::timeval {
        tv_sec: 1,
        tv_usec: 0,
    };
    if unsafe {
        libc::bind(
            raw,
            (&addr as *const libc::sockaddr_ll).cast(),
            std::mem::size_of_val(&addr) as u32,
        )
    } < 0
    {
        return Err(io::Error::last_os_error().to_string());
    }
    unsafe {
        libc::setsockopt(
            raw,
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            (&timeout as *const libc::timeval).cast(),
            std::mem::size_of_val(&timeout) as u32,
        );
    }
    fs::create_dir_all("/run/netberry").map_err(|e| e.to_string())?;
    let file = format!("/run/netberry/auth-{iface}.json");
    let temp = format!("{file}.tmp");
    let reset = format!("/run/netberry/auth-reset-{iface}.json");
    let mut previous = identity(iface);
    let mut events = BTreeSet::new();
    let mut last = Instant::now() - Duration::from_secs(2);
    loop {
        let current = identity(iface);
        if current != previous {
            events.clear();
            previous = current;
        }
        if let Ok(b) = fs::read_to_string(&reset) {
            if let Ok(r) = serde_json::from_str::<Value>(&b) {
                if r["layer"] == "dot1x" {
                    events
                        .retain(|s| !["eapol", "eap_request", "eap_tls", "eap_success"].contains(s))
                } else if r["layer"] == "macsec" {
                    events.retain(|s| !["mka", "macsec_frame"].contains(s))
                }
            }
            let _ = fs::remove_file(&reset);
        }
        let mut header = [0u8; 96];
        let n = unsafe {
            libc::recv(
                socket.as_raw_fd(),
                header.as_mut_ptr().cast(),
                header.len(),
                0,
            )
        };
        if n > 0 && previous["carrier"] == "1" {
            if let Some(e) = event(&header[..n as usize]) {
                events.insert(e);
            }
        }
        if last.elapsed() >= Duration::from_secs(2) {
            let mut value = previous.clone();
            value["events"] = json!(events);
            value["updated_at"] = json!(SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs_f64());
            fs::write(&temp, serde_json::to_vec(&value).unwrap()).map_err(|e| e.to_string())?;
            fs::rename(&temp, &file).map_err(|e| e.to_string())?;
            last = Instant::now();
        }
    }
}
#[cfg(not(target_os = "linux"))]
pub fn run(_: &str) -> Result<(), String> {
    Err("Observador requer Linux".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn header_classification() {
        let mut f = vec![0u8; 23];
        f[12] = 0x88;
        f[13] = 0x8e;
        f[15] = 5;
        assert_eq!(event(&f), Some("mka"));
        f[15] = 0;
        f[18] = 1;
        f[22] = 13;
        assert_eq!(event(&f), Some("eap_tls"));
        f[13] = 0xe5;
        assert_eq!(event(&f), Some("macsec_frame"));
        assert_eq!(event(&[0u8; 5]), None);
    }
    #[test]
    fn iface_no_paths() {
        for s in ["../x", "/eth0", "..", "-eth", ""] {
            assert!(!valid_iface(s))
        }
        assert!(valid_iface("eth1"));
    }
}
