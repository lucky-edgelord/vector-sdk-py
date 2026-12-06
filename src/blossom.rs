//! Which Blossom servers this account uploads files to: Vector's defaults, plus any you add (tried
//! first). Stored per account and published as the account's server list (BUD-03, kind 10063), as
//! the desktop app's Media Servers settings do.

use vector_sdk::vector_core::blossom_servers as bs;

fn key(url: &str) -> String {
    url.trim().trim_end_matches('/').to_lowercase()
}

fn saved() {
    // Publishing the list spawns a task, so it needs the runtime even when Python calls in from
    // its own thread (a plain, non-async method).
    let _rt = pyo3_async_runtimes::tokio::get_runtime().enter();
    bs::refresh_cache();
    bs::republish_blossom_servers_debounced();
}

/// Every server, defaults first, with whether it's on: `[{url, is_default, is_custom, enabled, status}]`.
pub fn list() -> serde_json::Value {
    serde_json::to_value(bs::list_all_servers()).unwrap_or_default()
}

/// The servers uploads try, in order.
pub fn enabled() -> Vec<String> {
    bs::compute_enabled_servers()
}

/// Use `url` (a default is switched back on; a new one is added and tried first). Returns its normalised URL.
pub fn add(url: &str) -> Result<String, String> {
    let url = bs::validate_url(url)?;
    if bs::is_default_server(&url) {
        let mut off = bs::load_disabled_default_blossom_servers()?;
        off.retain(|d| key(d) != key(&url));
        bs::save_disabled_default_blossom_servers(&off)?;
    } else {
        let mut customs = bs::load_custom_blossom_servers()?;
        match customs.iter_mut().find(|c| key(&c.url) == key(&url)) {
            Some(c) => c.enabled = true,
            None => customs.push(bs::CustomBlossomServer { url: url.clone(), enabled: true }),
        }
        bs::save_custom_blossom_servers(&customs)?;
    }
    saved();
    Ok(url)
}

/// Stop using `url` (a default is switched off; an added one is removed). False if it wasn't in use.
pub fn remove(url: &str) -> Result<bool, String> {
    let k = key(url);
    let found = if bs::is_default_server(url) {
        let mut off = bs::load_disabled_default_blossom_servers()?;
        let was_on = !off.iter().any(|d| key(d) == k);
        if was_on {
            off.push(k.clone());
            bs::save_disabled_default_blossom_servers(&off)?;
        }
        was_on
    } else {
        let mut customs = bs::load_custom_blossom_servers()?;
        let before = customs.len();
        customs.retain(|c| key(&c.url) != k);
        let gone = customs.len() != before;
        if gone {
            bs::save_custom_blossom_servers(&customs)?;
        }
        gone
    };
    if found {
        saved();
    }
    Ok(found)
}

/// Use exactly `urls`, in this order. With `keep_defaults`, Vector's defaults stay on after them as fallbacks.
pub fn set(urls: &[String], keep_defaults: bool) -> Result<Vec<String>, String> {
    let urls = urls.iter().map(|u| bs::validate_url(u)).collect::<Result<Vec<_>, _>>()?;
    let mut customs: Vec<bs::CustomBlossomServer> = Vec::new();
    for u in urls.iter().filter(|u| !bs::is_default_server(u)) {
        if !customs.iter().any(|c| key(&c.url) == key(u)) {
            customs.push(bs::CustomBlossomServer { url: u.clone(), enabled: true });
        }
    }
    let off: Vec<String> = if keep_defaults {
        Vec::new()
    } else {
        bs::DEFAULT_BLOSSOM_SERVERS.iter().filter(|d| !urls.iter().any(|u| key(u) == key(d))).map(|d| d.to_string()).collect()
    };
    bs::save_custom_blossom_servers(&customs)?;
    bs::save_disabled_default_blossom_servers(&off)?;
    saved();
    Ok(enabled())
}

/// Back to Vector's defaults only.
pub fn reset() -> Result<Vec<String>, String> {
    set(&[], true)
}
