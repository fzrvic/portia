//! Outbound address policy for URL imports.
use std::{
    collections::HashSet,
    env,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::Arc,
};

use reqwest::{
    dns::{Addrs, Name, Resolve, Resolving},
    Certificate, Client, ClientBuilder, Proxy, Url,
};

use super::client::DownloadError;

const PROXY_URL: &str = "URL_IMPORT_TRUSTED_PROXY_URL";
const PROXY_HOSTS: &str = "URL_IMPORT_PROXY_ALLOWED_HOSTS";
const PROXY_CA: &str = "URL_IMPORT_PROXY_CA_FILE";

#[derive(Default)]
pub(super) enum DownloadNetwork {
    #[default]
    Direct,
    TrustedProxy {
        client: Client,
        allowed_hosts: HashSet<String>,
    },
}

impl DownloadNetwork {
    pub(super) fn from_env() -> Result<Self, String> {
        let proxy_url = setting(PROXY_URL)?;
        let hosts = setting(PROXY_HOSTS)?;
        let ca_file = setting(PROXY_CA)?;
        let Some(proxy_url) = proxy_url else {
            if hosts.is_some() || ca_file.is_some() {
                return Err(format!("{PROXY_HOSTS} and {PROXY_CA} require {PROXY_URL}"));
            }
            return Ok(Self::Direct);
        };
        let allowed_hosts = parse_proxy_hosts(hosts.as_deref().unwrap_or_default())?;
        let ca_bundle = ca_file
            .map(|file| std::fs::read(file).map_err(|_| format!("Could not read {PROXY_CA}")))
            .transpose()?;
        Self::trusted_proxy(&proxy_url, allowed_hosts, ca_bundle.as_deref())
    }

    fn trusted_proxy(
        proxy_url: &str,
        allowed_hosts: HashSet<String>,
        ca_bundle: Option<&[u8]>,
    ) -> Result<Self, String> {
        let url = Url::parse(proxy_url).map_err(|_| format!("Invalid {PROXY_URL}"))?;
        if !matches!(url.scheme(), "http" | "https")
            || url.host().is_none()
            || url.path() != "/"
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(format!(
                "{PROXY_URL} must be an HTTP or HTTPS proxy endpoint"
            ));
        }
        let proxy = Proxy::https(url).map_err(|_| format!("Invalid {PROXY_URL}"))?;
        let mut builder = client_builder().proxy(proxy);
        if let Some(pem) = ca_bundle {
            let certs = Certificate::from_pem_bundle(pem)
                .map_err(|_| format!("{PROXY_CA} must contain PEM certificates"))?;
            if certs.is_empty() {
                return Err(format!("{PROXY_CA} must contain PEM certificates"));
            }
            for cert in certs {
                builder = builder.add_root_certificate(cert);
            }
        }
        let client = builder
            .build()
            .map_err(|_| "Could not build trusted URL import proxy client")?;
        Ok(Self::TrustedProxy {
            client,
            allowed_hosts,
        })
    }

    pub(super) async fn client_for_destination(&self, url: &Url) -> Result<Client, DownloadError> {
        match self {
            Self::Direct => direct_client(url).await,
            Self::TrustedProxy {
                client,
                allowed_hosts,
            } => {
                // The proxy must enforce the public-address policy at connection time.
                if url.scheme() != "https"
                    || url.port_or_known_default() != Some(443)
                    || !url
                        .host_str()
                        .is_some_and(|host| allowed_hosts.contains(host))
                {
                    return Err(DownloadError::Destination);
                }
                Ok(client.clone())
            }
        }
    }
}

fn setting(name: &str) -> Result<Option<String>, String> {
    match env::var(name) {
        Ok(value) => Ok((!value.trim().is_empty()).then(|| value.trim().to_owned())),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(env::VarError::NotUnicode(_)) => Err(format!("{name} must be valid UTF-8")),
    }
}

fn parse_proxy_hosts(hosts: &str) -> Result<HashSet<String>, String> {
    hosts
        .split(',')
        .map(|host| {
            let host = host.trim().to_ascii_lowercase();
            let valid_labels = host.len() <= 253
                && host.contains('.')
                && host.split('.').all(|label| {
                    !label.is_empty()
                        && label.len() <= 63
                        && !label.starts_with('-')
                        && !label.ends_with('-')
                        && label
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                });
            if valid_labels
                && Url::parse(&format!("https://{host}/"))
                    .ok()
                    .is_some_and(|url| {
                        url.host_str() == Some(host.as_str()) && host.parse::<IpAddr>().is_err()
                    })
            {
                Ok(host)
            } else {
                Err(format!(
                    "{PROXY_HOSTS} must list exact DNS hostnames separated by commas"
                ))
            }
        })
        .collect()
}

fn client_builder() -> ClientBuilder {
    Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(10))
        .read_timeout(std::time::Duration::from_secs(30))
}

async fn direct_client(url: &Url) -> Result<Client, DownloadError> {
    let port = url
        .port_or_known_default()
        .ok_or(DownloadError::Destination)?;
    let host = url.host_str().ok_or(DownloadError::Destination)?;
    let builder = client_builder();

    let addresses = if let Ok(address) = host.trim_matches(['[', ']']).parse::<IpAddr>() {
        if !is_public(address) {
            return Err(DownloadError::Destination);
        }
        vec![SocketAddr::new(address, port)]
    } else {
        let addresses: Vec<SocketAddr> = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            tokio::net::lookup_host((host, port)),
        )
        .await
        .map_err(|_| DownloadError::Timeout)?
        .map_err(|_| DownloadError::Network)?
        .collect();
        if addresses.is_empty() || addresses.iter().any(|address| !is_public(address.ip())) {
            return Err(DownloadError::Destination);
        }
        addresses
    };

    // Supply only the addresses checked for this request. An unexpected lookup
    // must fail instead of falling back to the system resolver.
    builder
        .dns_resolver(Arc::new(CheckedResolver {
            host: host.to_owned(),
            addresses,
        }))
        .build()
        .map_err(|_| DownloadError::Network)
}

struct CheckedResolver {
    host: String,
    addresses: Vec<SocketAddr>,
}

impl Resolve for CheckedResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let addresses = name
            .as_str()
            .eq_ignore_ascii_case(&self.host)
            .then(|| self.addresses.clone());
        Box::pin(async move {
            let addresses =
                addresses.ok_or_else(|| std::io::Error::other("Destination not approved"))?;
            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_public_v4(address),
        IpAddr::V6(address) => is_public_v6(address),
    }
}

fn is_public_v4(address: Ipv4Addr) -> bool {
    !matches!(
        address.octets(),
        [0 | 10 | 127 | 224..=255, ..]
            | [100, 64..=127, ..]
            | [169, 254, ..]
            | [172, 16..=31, ..]
            | [192, 0, 0 | 2, _]
            | [192, 88, 99, _]
            | [192, 168, ..]
            | [198, 18 | 19, ..]
            | [198, 51, 100, _]
            | [203, 0, 113, _]
    )
}

fn is_public_v6(address: Ipv6Addr) -> bool {
    // Restrict to global unicast and exclude special-purpose allocations within it.
    matches!(address.segments(), [0x2000..=0x3fff, ..])
        && !matches!(
            address.segments(),
            [0x2001, 0..=0x01ff | 0x0db8, ..] | [0x2002, ..] | [0x3fff, 0..=0x0fff, ..]
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_allowlist_requires_exact_dns_names() {
        let hosts = parse_proxy_hosts("Earthquake.USGS.gov, waterdata.usgs.gov").unwrap();
        assert!(hosts.contains("earthquake.usgs.gov"));
        assert!(!hosts.contains("example.earthquake.usgs.gov"));

        for value in [
            "",
            "*.usgs.gov",
            "earthquake.usgs.gov:443",
            "https://usgs.gov",
            "127.0.0.1",
            "127.1",
            "usgs.gov.",
        ] {
            assert!(parse_proxy_hosts(value).is_err(), "{value}");
        }
    }

    #[tokio::test]
    async fn trusted_proxy_uses_connect_only_for_approved_https_hosts() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let proxy = DownloadNetwork::trusted_proxy(
            &format!("http://{}", listener.local_addr().unwrap()),
            parse_proxy_hosts("files.example.com").unwrap(),
            None,
        )
        .unwrap();
        for url in [
            "https://blocked.example.com/data.csv",
            "https://sub.files.example.com/data.csv",
            "http://files.example.com/data.csv",
            "https://files.example.com:8443/data.csv",
            "https://127.0.0.1/data.csv",
        ] {
            let url = Url::parse(url).unwrap();
            assert_eq!(
                proxy.client_for_destination(&url).await.unwrap_err(),
                DownloadError::Destination
            );
        }

        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            while !bytes.ends_with(b"\r\n\r\n") {
                assert!(bytes.len() < 2048);
                bytes.push(socket.read_u8().await.unwrap());
            }
            assert!(bytes.starts_with(b"CONNECT files.example.com:443 HTTP/1.1\r\n"));
            socket
                .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n")
                .await
                .unwrap();
        });

        let url = Url::parse("https://files.example.com/data.csv").unwrap();
        let client = proxy.client_for_destination(&url).await.unwrap();
        assert!(client.get(url).send().await.unwrap_err().is_connect());
        tokio::time::timeout(std::time::Duration::from_secs(3), handle)
            .await
            .unwrap()
            .unwrap();
    }

    #[test]
    fn proxy_configuration_rejects_non_http_endpoints_and_invalid_ca_bundles() {
        let hosts = || parse_proxy_hosts("files.example.com").unwrap();
        assert!(DownloadNetwork::trusted_proxy("socks5://proxy.example", hosts(), None).is_err());
        assert!(
            DownloadNetwork::trusted_proxy("http://proxy.example/path", hosts(), None).is_err()
        );
        assert!(DownloadNetwork::trusted_proxy(
            "http://proxy.example",
            hosts(),
            Some(b"no certificates")
        )
        .is_err());
    }

    #[test]
    fn accepts_public_and_rejects_special_purpose_addresses() {
        for host in ["8.8.8.8", "2606:4700::1111"] {
            assert!(is_public(host.parse().unwrap()), "{host}");
        }
        for host in [
            "127.0.0.1",
            "169.254.169.254",
            "10.0.0.1",
            "100.64.1.1",
            "192.0.2.1",
            "::1",
            "::ffff:127.0.0.1",
            "fe80::1",
            "fc00::1",
            "2001:db8::1",
        ] {
            assert!(!is_public(host.parse().unwrap()), "{host}");
        }
    }
}
