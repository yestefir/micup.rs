use crate::{Error, Result};
use reqwest::{Response, StatusCode, Url};
use serde::Deserialize;

pub const DEFAULT_ORIGIN: &str = "https://micup.gg";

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
    gateway: String,
    media: Option<String>,
    static_cdn: Option<String>,
    invite: Option<String>,
}

impl Endpoints {
    pub(crate) async fn discover(http: &reqwest::Client, raw_origin: &str) -> Result<Self> {
        let origin = parse(raw_origin, &["http", "https"])
            .filter(|url| url.path() == "/" && url.query().is_none())
            .filter(|url| url.scheme() == "https" || is_loopback(url))
            .ok_or(Error::Configuration("invalid Micup origin"))?;
        let url = origin
            .join("/.well-known/fluxer")
            .map_err(|_| Error::Configuration("invalid Micup origin"))?;
        let response = http.get(url).send().await.map_err(Error::http)?;
        if response.status() != StatusCode::OK {
            return Err(Error::Discovery("Micup discovery request failed"));
        }
        let document: Document = serde_json::from_slice(&read_body(response, 1 << 20).await?)?;
        let advertised = document.endpoints;
        let api = parse(&advertised.api_public, &["http", "https"])
            .filter(|url| url.origin() == origin.origin() && url.query().is_none())
            .ok_or(Error::Discovery("Micup API origin mismatch"))?;
        let gateway_scheme = if origin.scheme() == "https" {
            "wss"
        } else {
            "ws"
        };
        let gateway = parse(&advertised.gateway, &[gateway_scheme])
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

fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(host)) => host == "localhost",
        Some(url::Host::Ipv4(address)) => address.is_loopback(),
        Some(url::Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

fn web_url(raw: &str) -> Option<Url> {
    parse(raw, &["http", "https"])
}

fn parse(raw: &str, schemes: &[&str]) -> Option<Url> {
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
