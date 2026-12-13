//! Pembersih parameter tracking + HTTPS upgrade.
use url::Url;

const TRACKING_PARAMS: &[&str] = &[
    "fbclid", "gclid", "dclid", "gbraid", "wbraid", "msclkid", "yclid", "twclid", "ttclid",
    "igshid", "mc_cid", "mc_eid", "_ga", "_gl", "_hsenc", "_hsmi", "mkt_tok", "oly_anon_id",
    "oly_enc_id", "vero_id", "ref_src",
];

fn is_tracking(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    k.starts_with("utm_") || TRACKING_PARAMS.contains(&k.as_str())
}

/// Hapus parameter pelacak. Mengembalikan input apa adanya bila tidak ada yang berubah.
pub fn sanitize(input: &str) -> String {
    let Ok(mut url) = Url::parse(input) else { return input.to_string() };
    if url.query().is_none() {
        return input.to_string();
    }
    let total = url.query_pairs().count();
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(k, _)| !is_tracking(k))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if kept.len() == total {
        return input.to_string();
    }
    if kept.is_empty() {
        url.set_query(None);
    } else {
        url.query_pairs_mut().clear().extend_pairs(kept);
    }
    url.to_string()
}

fn is_local(host: &str) -> bool {
    host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.parse::<std::net::IpAddr>().map_or(false, |ip| match ip {
            std::net::IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
            std::net::IpAddr::V6(v6) => v6.is_loopback(),
        })
}

/// Upgrade http:// -> https:// (kecuali host lokal/LAN).
pub fn upgrade_https(input: &str) -> String {
    if let Ok(mut u) = Url::parse(input) {
        if u.scheme() == "http" && !u.host_str().map_or(true, is_local) && u.set_scheme("https").is_ok() {
            return u.to_string();
        }
    }
    input.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_utm_and_click_ids() {
        assert_eq!(
            sanitize("https://shop.com/item?id=42&utm_source=fb&utm_medium=ad&fbclid=abc&gclid=x"),
            "https://shop.com/item?id=42"
        );
    }

    #[test]
    fn removes_query_entirely_when_only_trackers() {
        assert_eq!(sanitize("https://a.com/p?utm_campaign=z#top"), "https://a.com/p#top");
    }

    #[test]
    fn case_insensitive() {
        assert_eq!(sanitize("https://a.com/?UTM_Source=x&q=1"), "https://a.com/?q=1");
    }

    #[test]
    fn untouched_when_clean() {
        let u = "https://a.com/search?q=rust%20lang&page=2";
        assert_eq!(sanitize(u), u);
        assert_eq!(sanitize("not a url"), "not a url");
    }

    #[test]
    fn https_upgrade() {
        assert_eq!(upgrade_https("http://example.com/a?b=1"), "https://example.com/a?b=1");
        assert_eq!(upgrade_https("https://example.com/"), "https://example.com/");
    }

    #[test]
    fn https_upgrade_skips_local() {
        for u in ["http://localhost:3000/", "http://127.0.0.1/", "http://192.168.1.1/", "http://printer.local/"] {
            assert_eq!(upgrade_https(u), u);
        }
    }
}
