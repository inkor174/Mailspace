use futures_util::StreamExt;
use hickory_resolver::{proto::rr::RData, TokioResolver};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::{Mutex, Semaphore},
};
use tokio_native_tls::TlsConnector;

const MAX_XML: usize = 128 * 1024;
const NETWORK_TIMEOUT: Duration = Duration::from_secs(5);

pub struct MailServerDiscovery {
    cache: Mutex<HashMap<String, (Option<DiscoveryResult>, Instant)>>,
    domain_locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    network_slots: Semaphore,
}

impl Default for MailServerDiscovery {
    fn default() -> Self {
        Self {
            cache: Mutex::new(HashMap::new()),
            domain_locks: Mutex::new(HashMap::new()),
            network_slots: Semaphore::new(4),
        }
    }
}

impl MailServerDiscovery {
    pub async fn discover(&self, domain: &str) -> Result<Option<DiscoveryResult>, String> {
        if !valid_domain(domain) {
            return Err("Enter a valid email domain.".into());
        }
        if let Some((result, expiry)) = self.cache.lock().await.get(domain) {
            if *expiry > Instant::now() {
                return Ok(result.clone());
            }
        }
        let domain_lock = self
            .domain_locks
            .lock()
            .await
            .entry(domain.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone();
        let _domain_guard = domain_lock.lock().await;
        if let Some((result, expiry)) = self.cache.lock().await.get(domain) {
            if *expiry > Instant::now() {
                return Ok(result.clone());
            }
        }
        let _permit = self
            .network_slots
            .acquire()
            .await
            .map_err(|_| "Discovery is unavailable.")?;
        let result = tokio::time::timeout(Duration::from_secs(35), discover_network(domain))
            .await
            .map_err(|_| "Mail server discovery timed out.")?;
        let ttl = if result.is_some() {
            Duration::from_secs(24 * 3600)
        } else {
            Duration::from_secs(10 * 60)
        };
        self.cache
            .lock()
            .await
            .insert(domain.to_string(), (result.clone(), Instant::now() + ttl));
        Ok(result)
    }

    pub async fn clear_cache(&self) {
        self.cache.lock().await.clear();
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveryResult {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub encryption: String,
    pub username_pattern: String,
    pub auth_methods: Vec<String>,
    pub source: String,
    pub requires_confirmation: bool,
}

pub fn valid_domain(domain: &str) -> bool {
    domain.len() <= 253
        && domain.contains('.')
        && domain.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

fn public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, _, _] = ip.octets();
            !(a == 0
                || a == 10
                || a == 127
                || a >= 224
                || (a == 100 && (64..=127).contains(&b))
                || (a == 169 && b == 254)
                || (a == 172 && (16..=31).contains(&b))
                || (a == 192 && b == 168)
                || (a == 198 && (b == 18 || b == 19)))
        }
        IpAddr::V6(ip) => {
            if let Some(mapped) = ip.to_ipv4_mapped() {
                return public_ip(IpAddr::V4(mapped));
            }
            !(ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_unique_local()
                || ip.is_unicast_link_local()
                || ip.is_multicast())
        }
    }
}

pub(crate) async fn public_addresses(host: &str, port: u16) -> Vec<SocketAddr> {
    if !valid_domain(host) {
        return Vec::new();
    }
    let Ok(Ok(addresses)) =
        tokio::time::timeout(NETWORK_TIMEOUT, tokio::net::lookup_host((host, port))).await
    else {
        return Vec::new();
    };
    addresses
        .filter(|address| public_ip(address.ip()))
        .take(4)
        .collect()
}

async fn fetch_xml(host: &str, path: &str, post: Option<String>) -> Option<String> {
    let address = public_addresses(host, 443).await.into_iter().next()?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve(host, address)
        .timeout(NETWORK_TIMEOUT)
        .build()
        .ok()?;
    let url = format!("https://{host}{path}");
    let request = match post {
        Some(body) => client
            .post(url)
            .header("Content-Type", "text/xml; charset=utf-8")
            .body(body),
        None => client.get(url),
    };
    let response = request.send().await.ok()?;
    if !response.status().is_success()
        || response
            .content_length()
            .is_some_and(|size| size > MAX_XML as u64)
    {
        return None;
    }
    let mut bytes = Vec::new();
    let mut chunks = response.bytes_stream();
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.ok()?;
        if bytes.len() + chunk.len() > MAX_XML {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).ok()
}

fn child_text<'a>(node: roxmltree::Node<'a, 'a>, name: &str) -> Option<&'a str> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == name)?
        .text()
}

pub fn parse_autoconfig(xml: &str, domain: &str, source: &str) -> Option<DiscoveryResult> {
    if xml.len() > MAX_XML
        || xml.to_ascii_lowercase().contains("<!doctype")
        || !valid_domain(domain)
    {
        return None;
    }
    let document = roxmltree::Document::parse(xml).ok()?;
    let provider = document
        .descendants()
        .find(|node| node.has_tag_name("emailProvider"))?;
    let name = child_text(provider, "displayShortName")
        .or_else(|| child_text(provider, "displayName"))
        .unwrap_or(domain)
        .trim()
        .to_string();
    let mut choices = Vec::new();
    for server in provider.children().filter(|node| {
        node.has_tag_name("incomingServer") && node.attribute("type") == Some("imap")
    }) {
        let Some(hostname) = child_text(server, "hostname") else {
            continue;
        };
        let host = hostname
            .trim()
            .to_ascii_lowercase()
            .replace("%emaildomain%", domain);
        if !valid_domain(&host) {
            continue;
        }
        let Some(port) =
            child_text(server, "port").and_then(|value| value.trim().parse::<u16>().ok())
        else {
            continue;
        };
        if port == 0 {
            continue;
        }
        let Some(socket_type) = child_text(server, "socketType") else {
            continue;
        };
        let encryption = match socket_type.trim().to_ascii_uppercase().as_str() {
            "SSL" => "tls",
            "STARTTLS" => "starttls",
            _ => continue,
        };
        let username_pattern = child_text(server, "username")
            .unwrap_or("%EMAILADDRESS%")
            .trim()
            .to_string();
        let auth_methods = server
            .children()
            .filter(|node| node.has_tag_name("authentication"))
            .filter_map(|node| node.text().map(|value| value.trim().to_ascii_lowercase()))
            .collect();
        choices.push(DiscoveryResult {
            name: name.clone(),
            host,
            port,
            encryption: encryption.into(),
            username_pattern,
            auth_methods,
            source: source.into(),
            requires_confirmation: false,
        });
    }
    choices
        .into_iter()
        .min_by_key(|config| if config.encryption == "tls" { 0 } else { 1 })
}

pub fn parse_autodiscover(xml: &str, domain: &str) -> Option<DiscoveryResult> {
    if xml.len() > MAX_XML
        || xml.to_ascii_lowercase().contains("<!doctype")
        || !valid_domain(domain)
    {
        return None;
    }
    let document = roxmltree::Document::parse(xml).ok()?;
    for protocol in document
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "Protocol")
    {
        if child_text(protocol, "Type").is_none_or(|value| value.trim() != "IMAP") {
            continue;
        }
        let Some(host) =
            child_text(protocol, "Server").map(|value| value.trim().to_ascii_lowercase())
        else {
            continue;
        };
        let Some(port) =
            child_text(protocol, "Port").and_then(|value| value.trim().parse::<u16>().ok())
        else {
            continue;
        };
        if !valid_domain(&host) || port == 0 {
            continue;
        }
        let encryption = if child_text(protocol, "SSL")
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("on"))
        {
            "tls"
        } else {
            "starttls"
        };
        return Some(DiscoveryResult {
            name: domain.into(),
            host,
            port,
            encryption: encryption.into(),
            username_pattern: "%EMAILADDRESS%".into(),
            auth_methods: vec!["password-cleartext".into()],
            source: "autodiscover".into(),
            requires_confirmation: false,
        });
    }
    None
}

async fn provider_autoconfig(domain: &str) -> Option<DiscoveryResult> {
    let endpoints = [
        (format!("autoconfig.{domain}"), "/mail/config-v1.1.xml"),
        (
            domain.to_string(),
            "/.well-known/autoconfig/mail/config-v1.1.xml",
        ),
    ];
    for (host, path) in endpoints {
        if let Some(xml) = fetch_xml(&host, path, None).await {
            if let Some(config) = parse_autoconfig(&xml, domain, "provider-autoconfig") {
                return Some(config);
            }
        }
    }
    None
}

async fn microsoft_autodiscover(domain: &str) -> Option<DiscoveryResult> {
    let body = format!("<Autodiscover xmlns=\"http://schemas.microsoft.com/exchange/autodiscover/outlook/requestschema/2006\"><Request><EMailAddress>autoconfig@{domain}</EMailAddress><AcceptableResponseSchema>http://schemas.microsoft.com/exchange/autodiscover/outlook/responseschema/2006a</AcceptableResponseSchema></Request></Autodiscover>");
    let xml = fetch_xml(
        &format!("autodiscover.{domain}"),
        "/autodiscover/autodiscover.xml",
        Some(body),
    )
    .await?;
    parse_autodiscover(&xml, domain)
}

async fn ispdb_online(domain: &str) -> Option<DiscoveryResult> {
    let xml = fetch_xml(
        "autoconfig.thunderbird.net",
        &format!("/v1.1/{domain}"),
        None,
    )
    .await?;
    parse_autoconfig(&xml, domain, "ispdb-online")
}

fn resolver() -> Option<TokioResolver> {
    TokioResolver::builder_tokio()
        .ok()
        .and_then(|builder| builder.build().ok())
}

async fn dns_srv(domain: &str) -> Option<DiscoveryResult> {
    let resolver = resolver()?;
    for (service, encryption) in [("_imaps._tcp", "tls"), ("_imap._tcp", "starttls")] {
        let Ok(records) = resolver.srv_lookup(format!("{service}.{domain}.")).await else {
            continue;
        };
        let mut choices = records
            .answers()
            .iter()
            .filter_map(|record| {
                let RData::SRV(record) = record.data() else {
                    return None;
                };
                let host = record
                    .target()
                    .to_utf8()
                    .trim_end_matches('.')
                    .to_ascii_lowercase();
                if !valid_domain(&host) || record.port() == 0 {
                    return None;
                }
                Some((
                    record.priority(),
                    DiscoveryResult {
                        name: domain.into(),
                        host,
                        port: record.port(),
                        encryption: encryption.into(),
                        username_pattern: "%EMAILADDRESS%".into(),
                        auth_methods: vec![],
                        source: "dns-srv".into(),
                        requires_confirmation: true,
                    },
                ))
            })
            .collect::<Vec<_>>();
        choices.sort_by_key(|choice| choice.0);
        for (_, config) in choices {
            if probe_imap(&config.host, config.port, &config.encryption).await {
                return Some(config);
            }
        }
    }
    None
}

fn mx_provider(host: &str) -> Option<(&'static str, &'static str, bool)> {
    if host.ends_with(".google.com") || host.ends_with(".googlemail.com") {
        Some(("Google", "imap.gmail.com", false))
    } else if host.ends_with(".protection.outlook.com") {
        Some(("Microsoft", "outlook.office365.com", true))
    } else if host.ends_with(".yahoodns.net") {
        Some(("Yahoo", "imap.mail.yahoo.com", false))
    } else if host.ends_with(".firstmail.ltd") {
        Some(("Firstmail", "imap.firstmail.ltd", false))
    } else {
        None
    }
}

async fn dns_mx(domain: &str) -> Option<DiscoveryResult> {
    let resolver = resolver()?;
    let records = resolver.mx_lookup(format!("{domain}.")).await.ok()?;
    for record in records.answers() {
        let RData::MX(record) = record.data() else {
            continue;
        };
        let exchange = record
            .exchange()
            .to_utf8()
            .trim_end_matches('.')
            .to_ascii_lowercase();
        if let Some((name, host, oauth_only)) = mx_provider(&exchange) {
            return Some(DiscoveryResult {
                name: name.into(),
                host: host.into(),
                port: 993,
                encryption: "tls".into(),
                username_pattern: "%EMAILADDRESS%".into(),
                auth_methods: if oauth_only {
                    vec!["oauth2".into()]
                } else {
                    vec!["password-cleartext".into()]
                },
                source: "dns-mx".into(),
                requires_confirmation: true,
            });
        }
    }
    None
}

async fn probe_imap(host: &str, port: u16, encryption: &str) -> bool {
    let connector = match native_tls::TlsConnector::new() {
        Ok(value) => TlsConnector::from(value),
        Err(_) => return false,
    };
    for address in public_addresses(host, port).await {
        let Ok(Ok(mut tcp)) =
            tokio::time::timeout(NETWORK_TIMEOUT, TcpStream::connect(address)).await
        else {
            continue;
        };
        if encryption == "starttls" {
            let mut greeting = [0u8; 512];
            if !matches!(tokio::time::timeout(NETWORK_TIMEOUT, tcp.read(&mut greeting)).await, Ok(Ok(size)) if size > 0 && greeting.starts_with(b"* "))
            {
                continue;
            }
            if tcp.write_all(b"a1 STARTTLS\r\n").await.is_err() {
                continue;
            }
            let mut response = [0u8; 512];
            if !matches!(tokio::time::timeout(NETWORK_TIMEOUT, tcp.read(&mut response)).await, Ok(Ok(size)) if size > 0 && response.starts_with(b"a1 OK"))
            {
                continue;
            }
        }
        let Ok(Ok(mut tls)) =
            tokio::time::timeout(NETWORK_TIMEOUT, connector.connect(host, tcp)).await
        else {
            continue;
        };
        if encryption == "starttls" {
            return true;
        }
        let mut greeting = [0u8; 512];
        if matches!(tokio::time::timeout(NETWORK_TIMEOUT, tls.read(&mut greeting)).await, Ok(Ok(size)) if size > 0 && greeting.starts_with(b"* "))
        {
            return true;
        }
    }
    false
}

async fn standard_probe(domain: &str) -> Option<DiscoveryResult> {
    for host in [
        format!("imap.{domain}"),
        format!("mail.{domain}"),
        domain.to_string(),
    ] {
        for (port, encryption) in [(993, "tls"), (143, "starttls")] {
            if probe_imap(&host, port, encryption).await {
                return Some(DiscoveryResult {
                    name: domain.into(),
                    host,
                    port,
                    encryption: encryption.into(),
                    username_pattern: "%EMAILADDRESS%".into(),
                    auth_methods: vec![],
                    source: "server-probe".into(),
                    requires_confirmation: true,
                });
            }
        }
    }
    None
}

pub async fn discover_network(domain: &str) -> Option<DiscoveryResult> {
    if !valid_domain(domain) {
        return None;
    }
    if let Some(config) = provider_autoconfig(domain).await {
        return Some(config);
    }
    if let Some(config) = microsoft_autodiscover(domain).await {
        return Some(config);
    }
    if let Some(config) = ispdb_online(domain).await {
        return Some(config);
    }
    if let Some(config) = dns_srv(domain).await {
        return Some(config);
    }
    if let Some(config) = dns_mx(domain).await {
        return Some(config);
    }
    standard_probe(domain).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_autoconfig_and_rejects_malicious_xml() {
        let xml = r#"<clientConfig><emailProvider><displayShortName>Test</displayShortName><incomingServer type="imap"><hostname>imap.example.com</hostname><port>143</port><socketType>STARTTLS</socketType><username>%EMAILLOCALPART%</username><authentication>password-cleartext</authentication></incomingServer></emailProvider></clientConfig>"#;
        let config = parse_autoconfig(xml, "example.com", "test").unwrap();
        assert_eq!(config.port, 143);
        assert_eq!(config.username_pattern, "%EMAILLOCALPART%");
        assert!(parse_autoconfig(
            "<!DOCTYPE x [<!ENTITY x SYSTEM 'file:///etc/passwd'>]><x/>",
            "example.com",
            "test"
        )
        .is_none());
        assert!(!valid_domain("localhost"));
        assert!(!public_ip("127.0.0.1".parse().unwrap()));
        assert!(!public_ip("::ffff:127.0.0.1".parse().unwrap()));
    }

    #[test]
    fn mx_is_only_a_provider_hint() {
        assert_eq!(
            mx_provider("mx.google.com"),
            Some(("Google", "imap.gmail.com", false))
        );
        assert!(mx_provider("mail.unknown.example").is_none());
    }

    #[test]
    fn autodiscover_skips_invalid_protocol_and_accepts_nonstandard_port() {
        let xml = r#"<Autodiscover><Response><Account><Protocol><Type>IMAP</Type><Server>invalid</Server><Port>993</Port><SSL>on</SSL></Protocol><Protocol><Type>IMAP</Type><Server>imap.example.com</Server><Port>1993</Port><SSL>on</SSL></Protocol></Account></Response></Autodiscover>"#;
        let config = parse_autodiscover(xml, "example.com").unwrap();
        assert_eq!(config.host, "imap.example.com");
        assert_eq!(config.port, 1993);
    }
}
