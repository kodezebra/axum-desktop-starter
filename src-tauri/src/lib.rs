pub mod identity;

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};

use mdns_sd::{ServiceDaemon, ServiceEvent};
use serde::Serialize;
use tauri::State;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredHost {
    pub host_id: String,
    pub name: String,
    pub address: String,
    pub hostname: String,
    pub port: u16,
    pub api_version: String,
    #[serde(skip)]
    pub fullname: String,
}

#[derive(Clone)]
pub struct DiscoveryState {
    hosts: Arc<Mutex<HashMap<String, DiscoveredHost>>>,
}

/// The only command the shell exposes. The bundled discovery page polls this;
/// remote (LAN host) content receives no Tauri permissions (see
/// capabilities/default.json), so it can never call it.
#[tauri::command]
fn list_hosts(state: State<'_, DiscoveryState>) -> Vec<DiscoveredHost> {
    let mut hosts: Vec<DiscoveredHost> = state
        .hosts
        .lock()
        .map(|m| m.values().cloned().collect())
        .unwrap_or_default();
    hosts.sort_by(|a, b| a.name.cmp(&b.name));
    hosts
}

fn browse_task(hosts: Arc<Mutex<HashMap<String, DiscoveredHost>>>) {
    let daemon = match ServiceDaemon::new() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("mDNS daemon failed to start: {e}");
            return;
        }
    };
    let receiver = match daemon.browse(identity::SERVICE_TYPE) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("mDNS browse failed: {e}");
            return;
        }
    };
    // The daemon lives here for the life of this thread.
    for event in receiver.iter() {
        match event {
            ServiceEvent::ServiceResolved(info) => {
                if !info.is_valid() {
                    continue;
                }
                let mut addrs: Vec<IpAddr> = info
                    .get_addresses_v4()
                    .into_iter()
                    .map(IpAddr::V4)
                    .filter(|ip| !ip.is_loopback())
                    .collect();
                addrs.sort();
                let Some(address) = addrs.first().map(|a| a.to_string()) else {
                    continue;
                };
                let host_id = info
                    .get_property_val_str("host_id")
                    .unwrap_or(&info.fullname)
                    .to_string();
                let host = DiscoveredHost {
                    name: info
                        .get_property_val_str("name")
                        .unwrap_or("App host")
                        .to_string(),
                    host_id,
                    address,
                    hostname: info.get_hostname().to_string(),
                    port: info.get_port(),
                    api_version: info
                        .get_property_val_str("api_version")
                        .unwrap_or("1")
                        .to_string(),
                    fullname: info.fullname.clone(),
                };
                if let Ok(mut map) = hosts.lock() {
                    if !map.contains_key(&host.fullname) {
                        eprintln!(
                            "mDNS host discovered: {} @ {}:{}",
                            host.name, host.address, host.port
                        );
                    }
                    map.insert(host.fullname.clone(), host);
                }
            }
            ServiceEvent::ServiceRemoved(_, fullname) => {
                if let Ok(mut map) = hosts.lock() {
                    map.remove(&fullname);
                }
            }
            _ => {}
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let hosts = Arc::new(Mutex::new(HashMap::new()));
    let browse_hosts = hosts.clone();
    std::thread::Builder::new()
        .name("mdns-browse".into())
        .spawn(move || browse_task(browse_hosts))
        .ok();

    tauri::Builder::default()
        .manage(DiscoveryState { hosts })
        .invoke_handler(tauri::generate_handler![list_hosts])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
