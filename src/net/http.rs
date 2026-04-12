// net/http.rs — Minimal no_std HTTP/1.1 client over smoltcp
//
// Changes vs original:
//   * Poll loop uses crate::arch::monotonic_ms() instead of a fake counter
//   * HTTP response body is separated from headers before returning
//   * Configurable timeout (default 5 s)

use alloc::string::String;
use alloc::vec::Vec;
use smoltcp::socket::tcp::{Socket, SocketBuffer};
use smoltcp::time::Instant;
use crate::net::NETWORK_STACK;
use crate::drivers::uart;

/// Fetch `http://<host>:<port><path>` and return the **response body** as a
/// UTF-8 string.
///
/// # Errors
/// Returns a `&'static str` describing the failure so the caller can print it
/// without heap allocation.
pub fn fetch_url(host: &str, port: u16, path: &str) -> Result<String, &'static str> {
    let mut stack_lock = NETWORK_STACK.lock();
    let Some((ref mut iface, ref mut sockets)) = *stack_lock else {
        return Err("net: network stack not initialised");
    };

    // 1. Resolve host
    let remote_addr = crate::net::resolve_dns(host)?;

    // 2. Create TCP socket
    let tcp_rx = SocketBuffer::new(alloc::vec![0u8; 8192]);
    let tcp_tx = SocketBuffer::new(alloc::vec![0u8; 4096]);
    let mut tcp_socket = Socket::new(tcp_rx, tcp_tx);
    tcp_socket.set_timeout(Some(smoltcp::time::Duration::from_secs(10)));
    let handle = sockets.add(tcp_socket);

    {
        let socket = sockets.get_mut::<Socket>(handle);
        uart::print("curl: connecting to ");
        uart::print(host);
        uart::println("...");
        socket
            .connect(iface.context(), (remote_addr, port), 49152)
            .map_err(|_| "curl: connect() failed")?;
    }

    // 3. Wait for TCP ESTABLISHED
    let deadline = crate::arch::monotonic_ms() + 5_000;
    let mut connected = false;

    loop {
        let now = crate::arch::monotonic_ms() as i64;
        let mut device = crate::net::ToubkalNetDevice;
        let _ = iface.poll(Instant::from_millis(now), &mut device, sockets);

        let socket = sockets.get_mut::<Socket>(handle);
        if socket.is_active() && socket.state() == smoltcp::socket::tcp::State::Established {
            connected = true;
            break;
        }
        if crate::arch::monotonic_ms() > deadline {
            break;
        }
        // Small cooperative delay
        for _ in 0..10_000 { unsafe { core::arch::asm!("nop") } }
    }

    if !connected {
        sockets.remove(handle);
        return Err("curl: connection timed out");
    }

    // 4. Send HTTP/1.1 request
    {
        let socket = sockets.get_mut::<Socket>(handle);
        let request = alloc::format!(
            "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: ToubkalOS/0.2\r\nAccept: */*\r\nConnection: close\r\n\r\n",
            path, host
        );
        socket.send_slice(request.as_bytes()).map_err(|_| "curl: send failed")?;
    }

    // 5. Receive response
    let mut raw = Vec::new();
    let deadline = crate::arch::monotonic_ms() + 10_000;

    loop {
        let now = crate::arch::monotonic_ms() as i64;
        let mut device = crate::net::ToubkalNetDevice;
        let _ = iface.poll(Instant::from_millis(now), &mut device, sockets);

        let socket = sockets.get_mut::<Socket>(handle);
        if socket.can_recv() {
            let mut buf = [0u8; 2048];
            if let Ok(n) = socket.recv_slice(&mut buf) {
                if n > 0 {
                    raw.extend_from_slice(&buf[..n]);
                }
            }
        }

        if !socket.is_active() || socket.state() == smoltcp::socket::tcp::State::Closed {
            break;
        }
        if crate::arch::monotonic_ms() > deadline {
            break;
        }
        for _ in 0..10_000 { unsafe { core::arch::asm!("nop") } }
    }

    sockets.remove(handle);

    if raw.is_empty() {
        return Err("curl: empty response");
    }

    // 6. Strip HTTP headers — return body only
    let body = strip_headers(&raw);
    String::from_utf8(body.to_vec()).map_err(|_| "curl: response is not valid UTF-8")
}

/// Find the `\r\n\r\n` header/body separator and return a slice of the body.
/// If no separator is found, returns the full response.
fn strip_headers(data: &[u8]) -> &[u8] {
    // Look for \r\n\r\n
    for i in 0..data.len().saturating_sub(3) {
        if &data[i..i + 4] == b"\r\n\r\n" {
            return &data[i + 4..];
        }
    }
    data // no headers found — return whole response
}
