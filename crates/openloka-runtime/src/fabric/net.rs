use std::net::TcpListener;

/// Returns `preferred` if `127.0.0.1:<preferred>` can be bound; otherwise asks the OS
/// for an available ephemeral loopback port so side-by-side OpenLoka + OEM instances
/// (or machines with busy ports) never collide on `11436` / `11437`.
pub fn resolve_available_loopback_port(preferred: u16) -> u16 {
    if preferred > 0 && TcpListener::bind(("127.0.0.1", preferred)).is_ok() {
        return preferred;
    }
    TcpListener::bind(("127.0.0.1", 0))
        .and_then(|listener| listener.local_addr())
        .map(|addr| addr.port())
        .unwrap_or(preferred)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_back_to_ephemeral_port_when_preferred_is_occupied() {
        let occupied = TcpListener::bind(("127.0.0.1", 0)).expect("bind test listener");
        let busy_port = occupied.local_addr().unwrap().port();

        let fallback = resolve_available_loopback_port(busy_port);
        assert_ne!(fallback, busy_port);
        assert!(fallback > 0);

        drop(occupied);
        let reclaimed = resolve_available_loopback_port(busy_port);
        assert_eq!(reclaimed, busy_port);
    }
}
