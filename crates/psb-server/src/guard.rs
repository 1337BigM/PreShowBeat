//! Garde contre les pages web tierces : Host sur toutes les routes, Origin sur `/ws`.
//!
//! Le serveur n'écoute que 127.0.0.1, mais une page ouverte dans le navigateur de
//! l'utilisateur peut viser `ws://127.0.0.1:<port>` (Origin étrangère) ou passer par un
//! nom DNS qui pointe vers 127.0.0.1 (Host étranger).

/// Le nom avant un `:port` facultatif est `127.0.0.1` ou `localhost` (casse ignorée).
pub fn host_allowed(host: Option<&str>) -> bool {
    let Some(host) = host else {
        return false;
    };
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };
    name == "127.0.0.1" || name.eq_ignore_ascii_case("localhost")
}

/// Absente : client hors navigateur, accepté. Sinon égalité exacte (casse ignorée) avec
/// l'origine du serveur lui-même ou une origine autorisée (WebView de l'app).
pub fn origin_allowed(origin: Option<&str>, port: u16, extra: &[String]) -> bool {
    let Some(origin) = origin else {
        return true;
    };
    let own = [
        format!("http://127.0.0.1:{port}"),
        format!("http://localhost:{port}"),
    ];
    own.iter()
        .chain(extra)
        .any(|allowed| allowed.eq_ignore_ascii_case(origin))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_must_be_loopback() {
        for ok in [
            "127.0.0.1:47800",
            "LOCALHOST:47801",
            "127.0.0.1",
            "localhost",
        ] {
            assert!(host_allowed(Some(ok)), "{ok}");
        }
        for ko in [
            "evil.com:47800",
            "127.0.0.1.evil.com",
            "[::1]:47800",
            "localhost.evil.com:47800",
            "",
        ] {
            assert!(!host_allowed(Some(ko)), "{ko}");
        }
        assert!(!host_allowed(None));
    }

    #[test]
    fn origin_rules() {
        let none: &[String] = &[];
        assert!(origin_allowed(None, 47800, none));
        assert!(origin_allowed(Some("http://127.0.0.1:47800"), 47800, none));
        assert!(origin_allowed(Some("HTTP://LOCALHOST:47800"), 47800, none));
        for ko in [
            "http://127.0.0.1:3000",
            "https://evil.com",
            "null",
            "http://127.0.0.1:47800.evil.com",
            "http://tauri.localhost",
        ] {
            assert!(!origin_allowed(Some(ko), 47800, none), "{ko}");
        }
        let extra = ["http://tauri.localhost".to_string()];
        assert!(origin_allowed(
            Some("http://tauri.localhost"),
            47800,
            &extra
        ));
    }
}
