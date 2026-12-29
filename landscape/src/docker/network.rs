use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr},
    str::FromStr,
};

use bollard::{
    Docker,
    models::{EndpointResource, Ipam, NetworkInspect},
    query_parameters::{InspectNetworkOptions, ListNetworksOptions},
};
use landscape_common::{
    dev::get_interface_index_by_name,
    docker::{
        DOCKER_NETWORK_BRIDGE_NAME_OPTION_KEY,
        network::{LandscapeDockerIpInfo, LandscapeDockerNetwork, LandscapeDockerNetworkContainer},
    },
    net::MacAddr,
};

pub async fn inspect_all_networks(
    docker: &Docker,
) -> Result<Vec<LandscapeDockerNetwork>, bollard::errors::Error> {
    let query: Option<ListNetworksOptions> = None;
    let networks = docker.list_networks(query).await?;

    let mut result = Vec::with_capacity(networks.len());
    for network in networks {
        if let Some(id) = &network.id
            && let Ok(net) = docker.inspect_network(id, None::<InspectNetworkOptions>).await
            && let Some(net) = convert_network(net)
        {
            result.push(net);
        }
    }

    Ok(result)
}

pub fn convert_network(net: NetworkInspect) -> Option<LandscapeDockerNetwork> {
    match (net.name, net.id) {
        (Some(name), Some(id)) => {
            //
            let mut containers = HashMap::new();
            if let Some(old_containers) = net.containers {
                for (key, value) in old_containers.into_iter() {
                    if let Some(container) = convert_container(value) {
                        containers.insert(key, container);
                    }
                }
            }

            let options = net.options.unwrap_or_default();

            // 只有真挂了网桥的容器网络才有接口名。`host` / `none` / 无 driver 的内置网络
            // 没有网桥，旧逻辑一律拼 `br-{id}` 会造出不存在的接口名，前端照着出行就是假行。
            let iface_name = pick_iface_name(net.driver.as_deref(), &options, &id)
                .filter(|name| get_interface_index_by_name(name).is_some())
                .unwrap_or_default();

            let ip_info = net.ipam.and_then(convert_ipam);

            Some(LandscapeDockerNetwork {
                name,
                iface_name,
                id,
                containers,
                options,
                driver: net.driver,
                ip_info,
            })
        }
        _ => None,
    }
}

/// 容器网络是否真的有一块可寻址的网桥：`bridge`（默认与自定义）、`macvlan`、`ipvlan` 才有；
/// `host` / `null` / 缺失 driver 的内置网络没有网桥，给 `None`。
pub fn pick_iface_name(
    driver: Option<&str>,
    options: &HashMap<String, String>,
    id: &str,
) -> Option<String> {
    let bridged = matches!(driver, Some("bridge") | Some("macvlan") | Some("ipvlan"));
    if !bridged {
        return None;
    }
    if let Some(name) = options.get(DOCKER_NETWORK_BRIDGE_NAME_OPTION_KEY) {
        return Some(name.to_string());
    }
    Some(format!("br-{}", id.get(..12).unwrap_or(id)))
}

fn convert_container(container: EndpointResource) -> Option<LandscapeDockerNetworkContainer> {
    if let Some(container_name) = container.name {
        let mac = container.mac_address.and_then(|mac_str| MacAddr::from_str(&mac_str));
        Some(LandscapeDockerNetworkContainer { name: container_name, mac })
    } else {
        None
    }
}

fn convert_ipam(ipam: Ipam) -> Option<LandscapeDockerIpInfo> {
    let config = ipam.config.as_ref().and_then(|c| c.first())?;
    let subnet = config.subnet.as_ref()?;
    let Ok(subnet) = cidr::Ipv4Inet::from_str(subnet) else {
        return None;
    };

    Some(LandscapeDockerIpInfo {
        subnet_ip: IpAddr::V4(subnet.address()),
        prefix: subnet.network_length(),
        gateway: IpAddr::V4(
            config
                .gateway
                .as_ref()
                .and_then(|gw| gw.parse::<Ipv4Addr>().ok())
                .unwrap_or_else(|| subnet.overflowing_add_u32(1).0.address()),
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn host_and_null_networks_have_no_iface() {
        assert_eq!(pick_iface_name(Some("host"), &opts(&[]), "0123456789abcdef"), None);
        assert_eq!(pick_iface_name(Some("null"), &opts(&[]), "0123456789abcdef"), None);
        assert_eq!(pick_iface_name(None, &opts(&[]), "0123456789abcdef"), None);
    }

    #[test]
    fn bridge_network_uses_option_name_when_docker_named_it() {
        assert_eq!(
            pick_iface_name(
                Some("bridge"),
                &opts(&[(DOCKER_NETWORK_BRIDGE_NAME_OPTION_KEY, "docker0")]),
                "0123456789abcdef"
            ),
            Some("docker0".to_string())
        );
    }

    #[test]
    fn bridge_without_option_falls_back_to_br_prefix_of_first_12_chars() {
        assert_eq!(
            pick_iface_name(Some("bridge"), &opts(&[]), "0123456789abcdef0123"),
            Some("br-0123456789ab".to_string())
        );
        // id 短于 12 位时整段照用，不 panic
        assert_eq!(pick_iface_name(Some("bridge"), &opts(&[]), "abc"), Some("br-abc".to_string()));
    }

    #[test]
    fn macvlan_and_ipvlan_keep_their_iface() {
        assert_eq!(
            pick_iface_name(Some("macvlan"), &opts(&[]), "0123456789abcdef"),
            Some("br-0123456789ab".to_string())
        );
    }
}
