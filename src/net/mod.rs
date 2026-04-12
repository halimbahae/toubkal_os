// net/mod.rs — smoltcp networking stack integration
//
// Changes vs original:
//   * poll() uses crate::arch::monotonic_ms() for real wall-clock milliseconds
//     instead of a fake `timestamp += 10` counter.  This is critical for
//     smoltcp's TCP retransmit and keepalive timers to behave correctly.

pub mod http;

use smoltcp::phy::{Device, DeviceCapabilities, Medium};
use smoltcp::time::Instant;
use smoltcp::iface::{Config, Interface, SocketSet};
use smoltcp::wire::{EthernetAddress, HardwareAddress, IpAddress, IpCidr, DnsQueryType};
use smoltcp::socket::icmp::{Socket as IcmpSocket, PacketBuffer as IcmpPacketBuffer};
use spin::{Mutex, Lazy};
use crate::drivers::virtio_net::NETWORK_INTERFACE;
use alloc::vec::Vec;

pub static NETWORK_STACK: Lazy<Mutex<Option<(Interface, SocketSet<'static>)>>> =
    Lazy::new(|| Mutex::new(None));

pub fn init() {
    let mut mac_addr = None;

    // Retry for up to 50 iterations to give the NIC time to be probed.
    for _ in 0..50 {
        {
            let iface_lock = NETWORK_INTERFACE.lock();
            if let Some(ref net) = *iface_lock {
                let m = net.mac_address();
                mac_addr = Some([m[0], m[1], m[2], m[3], m[4], m[5]]);
                crate::drivers::dmesg::log(&alloc::format!(
                    "net: VirtIO NIC ready — MAC {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
                    m[0], m[1], m[2], m[3], m[4], m[5]
                ));
                break;
            }
        }
        for _ in 0..10_000 { unsafe { core::arch::asm!("nop") } }
        crate::process::yield_now();
    }

    let mac_raw = match mac_addr {
        Some(m) => m,
        None => {
            crate::drivers::dmesg::log(
                "net: CRITICAL — VirtIO NIC not found after 50 retries. Network disabled.",
            );
            return;
        }
    };

    let mac = EthernetAddress(mac_raw);
    let mut device = ToubkalNetDevice;
    let mut config = Config::new(HardwareAddress::Ethernet(mac));
    // Use the lower bits of the MAC as a PRNG seed for smoltcp's ephemeral ports.
    config.random_seed = u64::from_le_bytes([
        mac_raw[0], mac_raw[1], mac_raw[2], mac_raw[3],
        mac_raw[4], mac_raw[5], 0, 0,
    ]);

    let now = Instant::from_millis(crate::arch::monotonic_ms() as i64);
    let mut iface = Interface::new(config, &mut device, now);

    // Start with no static IP — DHCP will populate this.
    iface.update_ip_addrs(|_| {});

    let mut sockets = SocketSet::new(alloc::vec![]);

    // 1. DHCP socket
    let dhcp = smoltcp::socket::dhcpv4::Socket::new();
    sockets.add(dhcp);

    // 2. ICMP socket (for ping support)
    let icmp_rx = IcmpPacketBuffer::new(
        alloc::vec![smoltcp::socket::icmp::PacketMetadata::EMPTY; 8],
        alloc::vec![0u8; 2048],
    );
    let icmp_tx = IcmpPacketBuffer::new(
        alloc::vec![smoltcp::socket::icmp::PacketMetadata::EMPTY; 8],
        alloc::vec![0u8; 2048],
    );
    sockets.add(IcmpSocket::new(icmp_rx, icmp_tx));

    // 3. DNS socket
    let dns_socket = smoltcp::socket::dns::Socket::new(
        &[], // No servers yet, DHCP will provide them
        alloc::vec![],
    );
    sockets.add(dns_socket);

    *NETWORK_STACK.lock() = Some((iface, sockets));
    crate::drivers::dmesg::log("net: smoltcp initialised — DHCP discovery started");
}

/// Resolve a hostname to an IP address.
///
/// Currently uses a small static table.  Phase 4 will replace this with a
/// real DNS/UDP client that queries the DHCP-provided name server.
pub fn resolve_dns(host: &str) -> Result<IpAddress, &'static str> {
    if let Ok(ip) = host.parse::<IpAddress>() {
        return Ok(ip);
    }

    let mut handle = None;
    {
        let mut lock = NETWORK_STACK.lock();
        if let Some((ref mut iface, ref mut sockets)) = *lock {
            for (_, s) in sockets.iter_mut() {
                if let smoltcp::socket::Socket::Dns(dns) = s {
                    if let Ok(h_dns) = dns.start_query(iface.context(), host, DnsQueryType::A) {
                        handle = Some(h_dns);
                        break;
                    }
                }
            }
        }
    }

    let query_handle = handle.ok_or("DNS: failed to start query")?;
    let start_tick = crate::arch::monotonic_ms();

    loop {
        crate::net::poll();
        
        {
            let mut lock = NETWORK_STACK.lock();
            if let Some((_, ref mut sockets)) = *lock {
                for (_, s) in sockets.iter_mut() {
                    if let smoltcp::socket::Socket::Dns(dns) = s {
                        match dns.get_query_result(query_handle) {
                            Ok(addrs) => {
                                if let Some(ip) = addrs.first() {
                                    return Ok(*ip);
                                }
                            }
                            Err(smoltcp::socket::dns::GetQueryResultError::Pending) => {}
                            Err(_) => return Err("DNS: query failed"),
                        }
                    }
                }
            }
        }

        if crate::arch::monotonic_ms() - start_tick > 5000 {
            return Err("DNS: timeout");
        }
        crate::process::yield_now();
    }
}

/// Returns the currently assigned IP address, if DHCP has completed.
#[allow(dead_code)]
pub fn get_ip() -> Option<smoltcp::wire::Ipv4Address> {
    let lock = NETWORK_STACK.lock();
    if let Some((ref iface, _)) = *lock {
        for cidr in iface.ip_addrs() {
            #[allow(irrefutable_let_patterns)]
            if let IpAddress::Ipv4(v4) = cidr.address() {
                return Some(v4);
            }
        }
    }
    None
}

/// Send an ICMP Echo Request and wait for a Reply.
pub fn icmp_ping(addr: IpAddress) -> Result<u64, &'static str> {
    let mut stack_lock = NETWORK_STACK.lock();
    let (_, ref mut sockets) = stack_lock.as_mut().ok_or("net: stack not ready")?;

    let handle = sockets
        .iter()
        .find(|(_, s)| matches!(s, smoltcp::socket::Socket::Icmp(_)))
        .map(|(h, _)| h)
        .ok_or("net: no ICMP socket")?;

    let socket = sockets.get_mut::<IcmpSocket>(handle);
    if !socket.can_send() {
        return Err("net: ICMP socket busy");
    }

    let echo_payload = [0xff; 8];
    let dst_ipv4 = match addr {
        IpAddress::Ipv4(v4) => v4,
        #[allow(unreachable_patterns)]
        _ => return Err("net: only IPv4 supported for ping"),
    };

    let start_time = crate::arch::monotonic_ms();
    socket.send_slice(&echo_payload, dst_ipv4.into()).map_err(|_| "net: ICMP send failed")?;

    // Drop lock before polling to avoid deadlock
    drop(stack_lock);

    loop {
        crate::net::poll();

        let mut lock = NETWORK_STACK.lock();
        if let Some((_, ref mut sockets)) = *lock {
            let socket = sockets.get_mut::<IcmpSocket>(handle);
            if socket.can_recv() {
                let mut rx_data = [0u8; 8];
                if let Ok((len, _)) = socket.recv_slice(&mut rx_data) {
                    if len == 8 && rx_data == echo_payload {
                        return Ok(crate::arch::monotonic_ms() - start_time);
                    }
                }
            }
        }

        if crate::arch::monotonic_ms() - start_time > 2000 {
            return Err("timeout");
        }
        crate::process::yield_now();
    }
}

/// Drive the smoltcp state machine.  Must be called regularly (e.g. from the
/// background task loop).  Uses the real hardware monotonic clock so TCP
/// timers are accurate.
pub fn poll() {
    let ms = crate::arch::monotonic_ms() as i64;
    let timestamp = Instant::from_millis(ms);

    let mut stack_lock = NETWORK_STACK.lock();
    if let Some((ref mut iface, ref mut sockets)) = *stack_lock {
        let mut device = ToubkalNetDevice;
        let _ = iface.poll(timestamp, &mut device, sockets);

        // Handle DHCP events.
        use smoltcp::socket::dhcpv4;
        let dhcp_handle = sockets
            .iter()
            .find(|(_, s)| matches!(s, smoltcp::socket::Socket::Dhcpv4(_)))
            .map(|(h, _)| h);

        if let Some(h) = dhcp_handle {
            let mut dns_servers = None;
            
            {
                let socket = sockets.get_mut::<dhcpv4::Socket>(h);
                if let Some(event) = socket.poll() {
                    match event {
                        dhcpv4::Event::Configured(config) => {
                            let ip  = config.address;
                            let gw  = config.router;
                            crate::drivers::dmesg::log(&alloc::format!(
                                "net: DHCP configured — IP: {}, gateway: {:?}", ip, gw
                            ));
                            iface.update_ip_addrs(|addrs| {
                                let _ = addrs.push(IpCidr::new(
                                    IpAddress::from(ip.address()),
                                    ip.prefix_len(),
                                ));
                            });
                            if let Some(router) = gw {
                                let _ = iface.routes_mut().add_default_ipv4_route(router);
                            }
                            // Extract DNS servers for the next block to avoid double borrow
                            dns_servers = Some(config.dns_servers.to_vec());
                        }
                        dhcpv4::Event::Deconfigured => {
                            crate::drivers::dmesg::log("net: DHCP deconfigured");
                            iface.update_ip_addrs(|addrs| addrs.clear());
                        }
                    }
                }
            }

            // Update DNS servers if we got them
            if let Some(servers) = dns_servers {
                let dns_socket_handle = sockets
                    .iter()
                    .find(|(_, s)| matches!(s, smoltcp::socket::Socket::Dns(_)))
                    .map(|(h, _)| h);

                if let Some(dns_h) = dns_socket_handle {
                    let dns_socket = sockets.get_mut::<smoltcp::socket::dns::Socket>(dns_h);
                    let mut dns_addrs = alloc::vec![];
                    for s in &servers {
                        dns_addrs.push(IpAddress::Ipv4(*s));
                    }
                    dns_socket.update_servers(&dns_addrs);
                }
            }
        }
    }
}

// ── Device implementation ─────────────────────────────────────────────────────

pub struct ToubkalNetDevice;

impl Device for ToubkalNetDevice {
    type RxToken<'a> = ToubkalRxToken;
    type TxToken<'a> = ToubkalTxToken;

    fn receive(&mut self, _timestamp: Instant) -> Option<(Self::RxToken<'_>, Self::TxToken<'_>)> {
        let mut iface_lock = NETWORK_INTERFACE.lock();
        if let Some(ref mut net) = *iface_lock {
            if net.can_recv() {
                if let Ok(rx_buffer) = net.receive() {
                    let data = rx_buffer.packet().to_vec();
                    let _ = net.recycle_rx_buffer(rx_buffer);
                    return Some((ToubkalRxToken(data), ToubkalTxToken));
                }
            }
        }
        None
    }

    fn transmit(&mut self, _timestamp: Instant) -> Option<Self::TxToken<'_>> {
        let mut iface_lock = NETWORK_INTERFACE.lock();
        if let Some(ref mut net) = *iface_lock {
            if net.can_send() {
                return Some(ToubkalTxToken);
            }
        }
        None
    }

    fn capabilities(&self) -> DeviceCapabilities {
        let mut caps = DeviceCapabilities::default();
        caps.max_transmission_unit = 1500;
        caps.max_burst_size = Some(1);
        caps.medium = Medium::Ethernet;
        caps
    }
}

pub struct ToubkalRxToken(Vec<u8>);

impl smoltcp::phy::RxToken for ToubkalRxToken {
    fn consume<R, F>(self, f: F) -> R
    where F: FnOnce(&[u8]) -> R {
        f(&self.0)
    }
}

pub struct ToubkalTxToken;

impl smoltcp::phy::TxToken for ToubkalTxToken {
    fn consume<R, F>(self, len: usize, f: F) -> R
    where F: FnOnce(&mut [u8]) -> R {
        let mut buffer = alloc::vec![0u8; len];
        let result = f(&mut buffer);
        let mut iface_lock = NETWORK_INTERFACE.lock();
        if let Some(ref mut net) = *iface_lock {
            use virtio_drivers::device::net::TxBuffer;
            if let Err(e) = net.send(TxBuffer::from(&buffer)) {
                crate::drivers::dmesg::log(&alloc::format!("net: TX failed: {:?}", e));
            }
        }
        result
    }
}
