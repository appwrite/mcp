//! Resolve public destinations once per hop and connect only to those addresses.
use ipnet::IpNet;
use std::{net::IpAddr, sync::LazyLock};
use tokio::time::{Duration, timeout};
static EXCLUDED: LazyLock<Vec<IpNet>> = LazyLock::new(|| {
    include_str!("blocked.txt")
        .lines()
        .map(|s| s.parse().unwrap())
        .collect()
});
fn public(addr: IpAddr) -> bool {
    let addr = addr.to_canonical();
    if let IpAddr::V6(v) = addr {
        let seg = v.segments();
        if seg[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
            return public(IpAddr::V4(std::net::Ipv4Addr::from(v.to_bits() as u32)));
        }
        if seg[0] & 0xe000 != 0x2000 {
            return false;
        }
    }
    !EXCLUDED.iter().any(|net| net.contains(&addr))
}
pub async fn pinned(target: &str, file: bool) -> Result<(reqwest::Client, reqwest::Url), String> {
    let err = if file {
        "Invalid or inaccessible public file URL."
    } else {
        "Invalid or inaccessible HTTPS destination."
    };
    let url = reqwest::Url::parse(target).map_err(|_| err)?;
    if (url.scheme() != "https" && !(file && url.scheme() == "http"))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || target.contains(['\\', '\r', '\n'])
    {
        return Err(err.into());
    }
    let host = url.host_str().ok_or(err)?.trim_matches(['[', ']']);
    let port = url.port_or_known_default().ok_or(err)?;
    let addresses = timeout(
        Duration::from_secs(5),
        tokio::net::lookup_host((host, port)),
    )
    .await
    .map_err(|_| err)?
    .map_err(|_| err)?
    .collect::<Vec<_>>();
    if addresses.is_empty() || addresses.iter().any(|a| !public(a.ip())) {
        return Err(err.into());
    }
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve_to_addrs(host, &addresses)
        .timeout(Duration::from_secs(if file { 30 } else { 10 }))
        .build()
        .map_err(|_| err)?;
    Ok((client, url))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restrict_destinations() {
        for value in [
            "::1",
            "127.0.0.1",
            "169.254.169.254",
            "::ffff:10.1.1.1",
            "64:ff9b::a00:1",
            "2001:db8::1",
            "192.0.2.1",
            "224.0.0.1",
        ] {
            assert!(!public(value.parse().unwrap()));
        }
        assert!(public("1.1.1.1".parse().unwrap()));
    }
}
