//! Fixed-window limits for a single application instance. No identity values are logged.
use crate::{
    auth::digest,
    model::{Config, Form, value},
    store,
};
use axum::{
    extract::{ConnectInfo, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

#[derive(serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    pub window_seconds: u64,
    pub auth_per_ip: u32,
    pub auth_per_identity: u32,
    pub posts_per_ip: u32,
    pub trust_loopback_proxy: bool,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            window_seconds: 300,
            auth_per_ip: 40,
            auth_per_identity: 12,
            posts_per_ip: 300,
            trust_loopback_proxy: false,
        }
    }
}

#[derive(Default)]
struct Buckets(HashMap<Vec<u8>, (Instant, u32)>);
impl Buckets {
    fn allow(&mut self, key: Vec<u8>, max: u32, window: u64) -> bool {
        let now = Instant::now();
        if self.0.len() >= 16384 {
            self.0.retain(|_, (end, _)| *end > now);
            if self.0.len() >= 16384 && !self.0.contains_key(&key) {
                return false;
            }
        }
        let new = (now + Duration::from_secs(window), 0);
        let bucket = self.0.entry(key).or_insert(new);
        if bucket.0 <= now {
            *bucket = new
        }
        if bucket.1 >= max {
            return false;
        }
        bucket.1 += 1;
        true
    }
}
static WINDOWS: LazyLock<Mutex<Buckets>> = LazyLock::new(Default::default);
impl Limits {
    fn client(&self, peer: IpAddr, h: &HeaderMap) -> IpAddr {
        if peer.is_loopback() && self.trust_loopback_proxy {
            return h
                .get("x-real-ip")
                .and_then(|h| h.to_str().ok())
                .and_then(|s| s.parse().ok())
                .unwrap_or(peer);
        }
        peer
    }
    pub fn allow(&self, peer: IpAddr, h: &HeaderMap, form: Option<&Form>) -> bool {
        let ip = self.client(peer, h);
        let mut buckets = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        let mut take = |key: String, max| buckets.allow(digest(&key), max, self.window_seconds);
        if !take(format!("post/{ip}"), self.posts_per_ip) {
            return false;
        }
        let Some(f) = form else { return true };
        let action = value(f, "action");
        if !matches!(
            action,
            "login"
                | "register"
                | "request_reset"
                | "request_registration"
                | "reset"
                | "attach_email"
                | "delete_account"
                | "change_password"
                | "verify_email"
        ) {
            return true;
        }
        if !take(format!("auth/{ip}"), self.auth_per_ip) {
            return false;
        }
        let identity = match action {
            "login" | "register" => value(f, "username"),
            "request_registration" | "request_reset" | "attach_email" => value(f, "email"),
            _ => return true,
        };
        take(
            format!("{action}/{}", identity.to_ascii_lowercase()),
            self.auth_per_identity,
        )
    }
    pub fn rejected(&self) -> Response {
        (
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, self.window_seconds.to_string())],
            "Too many attempts. Try again later.",
        )
            .into_response()
    }
}
pub async fn health(State(cfg): State<Arc<Config>>) -> StatusCode {
    match tokio::task::spawn_blocking(move || store::ready(&cfg, false)).await {
        Ok(Ok(())) => StatusCode::OK,
        _ => StatusCode::SERVICE_UNAVAILABLE,
    }
}
pub async fn mcp(
    State(cfg): State<Arc<Config>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    req: axum::extract::Request,
) -> Response {
    if !cfg.limits.allow(peer.ip(), req.headers(), None) {
        return cfg.limits.rejected();
    }
    crate::mcp::endpoint(State(cfg), req).await
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trust_only_explicit_loopback_proxy() {
        let mut limits = Limits::default();
        let mut h = HeaderMap::new();
        h.insert("x-real-ip", "192.0.2.1".parse().unwrap());
        let local = "127.0.0.1".parse().unwrap();
        let remote = "192.0.2.2".parse().unwrap();
        assert_eq!(limits.client(local, &h), local);
        limits.trust_loopback_proxy = true;
        assert_eq!(limits.client(remote, &h), remote);
        assert_eq!(limits.client(local, &h).to_string(), "192.0.2.1");
    }
}
