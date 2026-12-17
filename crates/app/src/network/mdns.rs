use anyhow::Context;
use app_core::identity;
use mdns_sd::{ServiceDaemon, ServiceInfo};

/// Advertise this host on the LAN via mDNS/DNS-SD. The returned daemon must
/// stay alive for as long as the service should be discoverable.
///
/// Discovery is not authentication: clients still authenticate to (or pair
/// with) the HTTP API itself. Pairing lands in a later phase; LAN mode is
/// opt-in via `--lan` and intended for trusted networks only.
pub fn advertise(host_id: &str, hostname: &str, port: u16) -> anyhow::Result<ServiceDaemon> {
    let daemon = ServiceDaemon::new().context("start mDNS daemon")?;
    let short: String = host_id.chars().take(8).collect();
    let instance = format!("{}-{short}", identity::APP_SLUG);
    let properties: [(&str, &str); 3] = [
        ("host_id", host_id),
        ("name", identity::APP_NAME),
        ("api_version", "1"),
    ];
    let info = ServiceInfo::new(
        identity::SERVICE_TYPE,
        &instance,
        hostname,
        (),
        port,
        &properties[..],
    )
    .context("build mDNS service info")?
    // With an empty ip list the daemon fills in this host's interface
    // addresses itself; without this the service announces with no
    // addresses and resolvers (correctly) treat it as invalid.
    .enable_addr_auto();
    daemon.register(info).context("register mDNS service")?;
    Ok(daemon)
}

pub fn lan_hostname(host_id: &str) -> String {
    let short: String = host_id.chars().take(6).collect();
    format!("{}-{short}.local.", identity::APP_SLUG)
}
