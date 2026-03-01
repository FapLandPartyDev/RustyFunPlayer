//! Checks for servers that listen on loopback for this user's programs only.
//! Every user on the machine can reach loopback, and a web page can send
//! requests to it through the browser.

use std::net::SocketAddr;

/// Whether the connecting process belongs to this user. Linux names the
/// owner of each socket. Only a socket owned by someone else is refused, so a
/// hidden table fails open.
#[cfg(target_os = "linux")]
pub(crate) fn same_user(peer: SocketAddr, local: SocketAddr) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(own) = std::fs::metadata("/proc/self").map(|meta| meta.uid()) else {
        return true;
    };
    owner(peer, local).is_none_or(|uid| uid == own)
}

/// The user owning the socket connected from `peer` to `local`.
#[cfg(target_os = "linux")]
fn owner(peer: SocketAddr, local: SocketAddr) -> Option<u32> {
    // The kernel prints each address as its in-memory 32-bit words.
    let key = |address: SocketAddr| {
        let words = match address {
            SocketAddr::V4(address) => format!("{:08X}", u32::from_ne_bytes(address.ip().octets())),
            SocketAddr::V6(address) => address
                .ip()
                .octets()
                .as_chunks::<4>()
                .0
                .iter()
                .map(|word| format!("{:08X}", u32::from_ne_bytes(*word)))
                .collect(),
        };
        format!("{words}:{:04X}", address.port())
    };
    let table = match peer {
        SocketAddr::V4(_) => "/proc/net/tcp",
        SocketAddr::V6(_) => "/proc/net/tcp6",
    };
    let table = std::fs::read_to_string(table).ok()?;
    let (peer, local) = (key(peer), key(local));
    table
        .lines()
        .skip(1)
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .find(|fields| {
            fields.get(1) == Some(&peer.as_str()) && fields.get(2) == Some(&local.as_str())
        })
        .and_then(|fields| fields.get(7)?.parse::<u32>().ok())
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn same_user(_peer: SocketAddr, _local: SocketAddr) -> bool {
    true
}

/// Whether a `Host` header names this computer by a loopback name, with or
/// without a port. A DNS rebinding page always sends its own domain.
pub(crate) fn loopback_host(host: &str) -> bool {
    let name = match host.strip_prefix('[') {
        Some(bracketed) => bracketed
            .split_once(']')
            .map_or(bracketed, |(name, _)| name),
        None => host.rsplit_once(':').map_or(host, |(name, _)| name),
    };
    name.eq_ignore_ascii_case("localhost")
        || name
            .parse::<std::net::IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

/// A page on a loopback address, or one an app loads from its own files,
/// such as Electron's `file://` or NW.js's `chrome-extension://`. Web pages
/// cannot claim those schemes. `null` is refused, since a sandboxed frame on
/// any site sends it.
pub(crate) fn local_origin(origin: &str) -> bool {
    let Some((scheme, authority)) = origin.split_once("://") else {
        return false;
    };
    if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
        loopback_host(authority)
    } else {
        !scheme.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn connections_from_this_user_are_recognized() -> Result<(), Box<dyn std::error::Error>> {
        for address in ["127.0.0.1:0", "[::1]:0"] {
            // Hosts without IPv6 have no ::1.
            let Ok(listener) = tokio::net::TcpListener::bind(address).await else {
                continue;
            };
            let client = tokio::net::TcpStream::connect(listener.local_addr()?).await?;
            let (server, peer) = listener.accept().await?;
            assert_eq!(peer, client.local_addr()?);
            assert!(same_user(peer, server.local_addr()?));
            // Found in the table, not passed for lack of an entry.
            #[cfg(target_os = "linux")]
            assert_eq!(
                owner(peer, server.local_addr()?),
                Some(rustix::process::getuid().as_raw())
            );
        }
        Ok(())
    }

    #[test]
    fn only_loopback_names_are_hosts_of_this_computer() {
        for host in [
            "localhost:5000",
            "LOCALHOST",
            "127.0.0.1:5000",
            "127.0.0.2",
            "[::1]:5000",
            "[::1]",
        ] {
            assert!(loopback_host(host), "{host}");
        }
        for host in [
            "evil.example:5000",
            "localhost.evil.example",
            "127.0.0.1.nip.io:5000",
            "0.0.0.0:5000",
            "[::ffff:7f00:1]:5000",
            "",
        ] {
            assert!(!loopback_host(host), "{host}");
        }
    }
}
