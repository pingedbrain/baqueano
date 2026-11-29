//! Agent card: tolerant model and interface negotiation (v1.0 preferred, v0.3 fallback).

use reqwest::Url;
use serde::Deserialize;

use crate::Error;
use crate::wire::Version;

/// Tolerant agent card: every field is optional and unknown fields are ignored.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub url: Option<String>,
    pub protocol_version: Option<String>,
    pub preferred_transport: Option<String>,
    pub additional_interfaces: Option<Vec<AdditionalInterface>>,
    pub supported_interfaces: Option<Vec<SupportedInterface>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportedInterface {
    pub url: Option<String>,
    pub protocol_binding: Option<String>,
    pub protocol_version: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AdditionalInterface {
    pub url: Option<String>,
    pub transport: Option<String>,
}

/// The chosen JSON-RPC endpoint and the protocol version it speaks.
#[derive(Debug)]
pub struct Endpoint {
    pub url: Url,
    pub version: Version,
}

/// Maps a protocol version string to a supported version by major.minor.
fn version_of(protocol_version: Option<&str>) -> Option<Version> {
    let mut parts = protocol_version?.splitn(3, '.');
    match (parts.next(), parts.next()) {
        (Some("1"), Some("0")) => Some(Version::V1),
        (Some("0"), Some("3")) => Some(Version::V03),
        _ => None,
    }
}

/// Resolves an interface URL from the card against the agent base URL. The card-supplied string
/// is never echoed in the error.
fn resolve(agent_base: &Url, interface: &str) -> Result<Url, Error> {
    agent_base
        .join(interface)
        .map_err(|_| Error::Protocol("invalid interface URL in agent card".into()))
}

/// Picks the JSON-RPC interface: v1.0 entry, then v0.3 entry, then the top-level v0.3 card.
/// `agent_base` is the agent URL with a trailing slash; relative interface URLs resolve against it.
pub fn negotiate(card: &Card, agent_base: &Url) -> Result<Endpoint, Error> {
    let supported = card.supported_interfaces.as_deref().unwrap_or_default();
    let is_jsonrpc = |i: &&SupportedInterface| {
        i.protocol_binding
            .as_deref()
            .is_some_and(|b| b.eq_ignore_ascii_case("JSONRPC"))
    };
    for want in [Version::V1, Version::V03] {
        let found = supported
            .iter()
            .filter(is_jsonrpc)
            .find(|i| version_of(i.protocol_version.as_deref()) == Some(want) && i.url.is_some());
        if let Some(url) = found.and_then(|i| i.url.as_deref()) {
            return Ok(Endpoint {
                url: resolve(agent_base, url)?,
                version: want,
            });
        }
    }

    let top_version = card.protocol_version.as_deref().unwrap_or("0.3.0");
    let preferred = card.preferred_transport.as_deref().unwrap_or("JSONRPC");
    if version_of(Some(top_version)) == Some(Version::V03) {
        let top_url = if preferred.eq_ignore_ascii_case("JSONRPC") {
            card.url.as_deref()
        } else {
            card.additional_interfaces
                .as_deref()
                .unwrap_or_default()
                .iter()
                .find(|a| {
                    a.transport
                        .as_deref()
                        .is_some_and(|t| t.eq_ignore_ascii_case("JSONRPC"))
                })
                .and_then(|a| a.url.as_deref())
        };
        if let Some(url) = top_url {
            return Ok(Endpoint {
                url: resolve(agent_base, url)?,
                version: Version::V03,
            });
        }
    }

    let mut offered: Vec<String> = supported
        .iter()
        .map(|i| {
            format!(
                "{}/{}",
                i.protocol_version.as_deref().unwrap_or("?"),
                i.protocol_binding.as_deref().unwrap_or("?")
            )
        })
        .collect();
    if card.url.is_some() || card.protocol_version.is_some() {
        offered.push(format!("{top_version}/{preferred}"));
    }
    let offered = if offered.is_empty() {
        "none".to_owned()
    } else {
        offered.join(", ")
    };
    Err(Error::NoInterface(offered))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn card(value: serde_json::Value) -> Card {
        serde_json::from_value(value).expect("fixture parses as a card")
    }

    fn base_url() -> reqwest::Url {
        reqwest::Url::parse("http://127.0.0.1:8080/agent/").expect("url")
    }

    #[test]
    fn v1_only_negotiates_v1() {
        let c = card(json!({
            "name": "x", "description": "x", "version": "0.1.0", "capabilities": {},
            "defaultInputModes": ["application/json"], "defaultOutputModes": ["application/json"],
            "skills": [],
            "supportedInterfaces": [{"url": "http://127.0.0.1:8080/", "protocolBinding": "JSONRPC", "protocolVersion": "1.0"}]
        }));
        let ep = negotiate(&c, &base_url()).expect("v1 negotiates");
        assert_eq!(ep.version, Version::V1);
        assert_eq!(ep.url.as_str(), "http://127.0.0.1:8080/");
    }

    #[test]
    fn v03_top_level_url_negotiates_v03() {
        let c = card(json!({
            "name": "x", "description": "x", "version": "0.1.0", "capabilities": {},
            "defaultInputModes": [], "defaultOutputModes": [], "skills": [],
            "protocolVersion": "0.3.0", "url": "http://127.0.0.1:8080/", "preferredTransport": "JSONRPC"
        }));
        let ep = negotiate(&c, &base_url()).expect("v0.3 negotiates");
        assert_eq!(ep.version, Version::V03);
        assert_eq!(ep.url.as_str(), "http://127.0.0.1:8080/");
    }

    #[test]
    fn v03_card_defaults_to_jsonrpc_when_transport_absent() {
        let c = card(json!({"name": "x", "url": "http://127.0.0.1:8080/"}));
        let ep = negotiate(&c, &base_url()).expect("default protocol 0.3.0 and JSONRPC");
        assert_eq!(ep.version, Version::V03);
    }

    #[test]
    fn both_present_v1_wins() {
        let c = card(json!({
            "name": "x",
            "protocolVersion": "0.3.0", "url": "http://127.0.0.1:9000/", "preferredTransport": "JSONRPC",
            "supportedInterfaces": [{"url": "http://127.0.0.1:8080/", "protocolBinding": "JSONRPC", "protocolVersion": "1.0"}]
        }));
        let ep = negotiate(&c, &base_url()).expect("negotiates");
        assert_eq!(ep.version, Version::V1);
        assert_eq!(ep.url.as_str(), "http://127.0.0.1:8080/");
    }

    #[test]
    fn v1_card_with_03_jsonrpc_entry_gives_v03() {
        let c = card(json!({
            "name": "x",
            "supportedInterfaces": [{"url": "http://127.0.0.1:8080/v03", "protocolBinding": "JSONRPC", "protocolVersion": "0.3"}]
        }));
        let ep = negotiate(&c, &base_url()).expect("negotiates");
        assert_eq!(ep.version, Version::V03);
        assert_eq!(ep.url.as_str(), "http://127.0.0.1:8080/v03");
    }

    #[test]
    fn grpc_and_http_json_only_is_no_interface_listing_pairs() {
        let c = card(json!({
            "name": "x",
            "supportedInterfaces": [
                {"url": "http://127.0.0.1:8080/grpc", "protocolBinding": "GRPC", "protocolVersion": "1.0"},
                {"url": "http://127.0.0.1:8080/rest", "protocolBinding": "HTTP+JSON", "protocolVersion": "1.0"}
            ]
        }));
        match negotiate(&c, &base_url()) {
            Err(Error::NoInterface(offered)) => {
                assert!(offered.contains("1.0/GRPC"), "offered: {offered}");
                assert!(offered.contains("1.0/HTTP+JSON"), "offered: {offered}");
            }
            other => panic!("expected NoInterface, got {other:?}"),
        }
    }

    #[test]
    fn relative_interface_url_is_resolved_against_agent_base() {
        let c = card(json!({
            "name": "x",
            "supportedInterfaces": [{"url": "rpc", "protocolBinding": "JSONRPC", "protocolVersion": "1.0"}]
        }));
        let ep = negotiate(&c, &base_url()).expect("negotiates");
        assert_eq!(ep.url.as_str(), "http://127.0.0.1:8080/agent/rpc");
    }

    #[test]
    fn invalid_interface_url_error_does_not_echo_the_card_value() {
        let c = card(json!({
            "name": "x",
            "supportedInterfaces": [{"url": "http://[secret-token", "protocolBinding": "JSONRPC", "protocolVersion": "1.0"}]
        }));
        match negotiate(&c, &base_url()) {
            Err(Error::Protocol(message)) => {
                assert!(!message.contains("secret-token"), "{message}")
            }
            other => panic!("expected Protocol, got {other:?}"),
        }
    }
}
