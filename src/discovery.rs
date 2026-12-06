use crate::{Error, Result};
use reqwest::{Response, StatusCode, Url};
use serde::Deserialize;

pub const DEFAULT_ORIGIN: &str = "https://micup.gg";
const MAX_DISCOVERY_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug)]
pub struct Endpoints {
    pub api: Url,
    pub gateway: Url,
    pub media: Option<Url>,
    pub static_cdn: Option<Url>,
    pub invite: Option<Url>,
}

#[derive(Deserialize)]
struct Document {
    endpoints: AdvertisedEndpoints,
}

#[derive(Deserialize)]
struct AdvertisedEndpoints {
    api_public: String,
    gateway: Option<String>,
    media: Option<String>,
    static_cdn: Option<String>,
    invite: Option<String>,
}

impl Endpoints {
    pub(crate) async fn discover(http: &reqwest::Client, raw_origin: &str) -> Result<Self> {
        let origin = parse_origin(raw_origin)?;
        let advertised = fetch_endpoints(http, &origin).await?;
        let api = validate_api(&advertised.api_public, &origin)?;
        let gateway_scheme = if origin.scheme() == "https" {
            "wss"
        } else {
            "ws"
        };
        let gateway = advertised
            .gateway
            .as_deref()
            .and_then(|gateway| parse(gateway, &[gateway_scheme]))
            .filter(|url| {
                url.host() == origin.host()
                    && url.port_or_known_default() == origin.port_or_known_default()
            })
            .ok_or(Error::Discovery("invalid Micup Gateway endpoint"))?;

        Ok(Self {
            api,
            gateway,
            media: advertised.media.as_deref().and_then(web_url),
            static_cdn: advertised.static_cdn.as_deref().and_then(web_url),
            invite: advertised.invite.as_deref().and_then(web_url),
        })
    }
}

pub(crate) async fn discover_api(http: &reqwest::Client, raw_origin: &str) -> Result<Url> {
    let origin = parse_origin(raw_origin)?;
    let advertised = fetch_endpoints(http, &origin).await?;
    validate_api(&advertised.api_public, &origin)
}

fn parse_origin(raw: &str) -> Result<Url> {
    parse(raw, &["http", "https"])
        .filter(|url| url.path() == "/" && url.query().is_none())
        .filter(|url| url.scheme() == "https" || is_loopback(url))
        .ok_or(Error::Configuration("invalid Micup origin"))
}

async fn fetch_endpoints(http: &reqwest::Client, origin: &Url) -> Result<AdvertisedEndpoints> {
    let url = origin
        .join("/.well-known/fluxer")
        .expect("validated Micup origin");
    let response = http.get(url).send().await.map_err(Error::http)?;
    if response.status() != StatusCode::OK {
        return Err(Error::Discovery("Micup discovery request failed"));
    }
    let document: Document =
        serde_json::from_slice(&read_body(response, MAX_DISCOVERY_BYTES).await?)?;
    Ok(document.endpoints)
}

fn validate_api(raw: &str, origin: &Url) -> Result<Url> {
    parse(raw, &["http", "https"])
        .filter(|url| url.origin() == origin.origin() && url.query().is_none())
        .ok_or(Error::Discovery("Micup API origin mismatch"))
}

pub(crate) fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(host)) => host == "localhost",
        Some(url::Host::Ipv4(address)) => address.is_loopback(),
        Some(url::Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

pub(crate) fn web_url(raw: &str) -> Option<Url> {
    parse(raw, &["http", "https"]).filter(|url| url.query().is_none())
}

pub(crate) fn parse(raw: &str, schemes: &[&str]) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    (schemes.contains(&url.scheme())
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none())
    .then_some(url)
}

pub(crate) async fn read_body(mut response: Response, limit: usize) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(Error::http)? {
        if chunk.len() > limit - body.len() {
            return Err(Error::ResponseTooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}
