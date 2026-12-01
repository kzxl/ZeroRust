//! # High-Throughput L7 HTTP/1.1 & WebSocket Reverse Proxy Engine
//!
//! Sub-millisecond stream forwarding utilizing aligned buffer pools and connection multiplexing.

pub mod buffer_pool;
pub mod pool;
pub mod websocket;

use buffer_pool::BufferPool;
use pool::UpstreamConnectionPool;
use std::sync::Arc;
use std::time::Instant;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::{timeout, Duration};

use crate::cluster::destination::Destination;
use crate::error::GatewayError;
use crate::routing::rule::RouteRule;

/// Reverse proxy engine for streaming L7 requests to upstreams.
pub struct ReverseProxy {
    buffer_pool: Arc<BufferPool>,
    timeout_duration: Duration,
    pool: Arc<UpstreamConnectionPool>,
}

impl ReverseProxy {
    pub fn new(
        buffer_pool: Arc<BufferPool>,
        timeout_ms: u64,
        pool: Arc<UpstreamConnectionPool>,
    ) -> Self {
        Self {
            buffer_pool,
            timeout_duration: Duration::from_millis(timeout_ms.max(1000)),
            pool,
        }
    }

    /// Forward client request to selected destination and stream response back.
    pub async fn forward(
        &self,
        client_stream: &mut TcpStream,
        destination: &Arc<Destination>,
        route: &Arc<RouteRule>,
        raw_header_bytes: &[u8],
        client_ip: &str,
    ) -> Result<u16, GatewayError> {
        let start_time = Instant::now();
        destination.record_start();

        let raw_addr = destination.address.trim();
        let host_port = raw_addr
            .trim_start_matches("http://")
            .trim_start_matches("https://");

        // Acquire warm connection from pool or establish new TCP stream
        let mut upstream = match self.pool.acquire(host_port).await {
            Some(s) => s,
            None => {
                let conn_res =
                    timeout(Duration::from_millis(3000), TcpStream::connect(host_port)).await;
                match conn_res {
                    Ok(Ok(stream)) => {
                        let _ = stream.set_nodelay(true);
                        stream
                    }
                    Ok(Err(e)) => {
                        destination.record_finish(false, start_time.elapsed().as_micros() as u64);
                        return Err(GatewayError::UpstreamConnectionFailed {
                            address: destination.address.clone(),
                            details: e.to_string(),
                        });
                    }
                    Err(_) => {
                        destination.record_finish(false, start_time.elapsed().as_micros() as u64);
                        return Err(GatewayError::UpstreamTimeout { timeout_ms: 3000 });
                    }
                }
            }
        };

        // Prepare rewritten request
        let header_str = match std::str::from_utf8(raw_header_bytes) {
            Ok(s) => s,
            Err(_) => {
                destination.record_finish(false, start_time.elapsed().as_micros() as u64);
                return Err(GatewayError::MalformedRequest {
                    reason: "Header is not valid UTF-8".to_string(),
                });
            }
        };

        let mut lines = header_str.lines();
        let request_line = match lines.next() {
            Some(l) => l,
            None => {
                destination.record_finish(false, start_time.elapsed().as_micros() as u64);
                return Err(GatewayError::MalformedRequest {
                    reason: "Empty request line".to_string(),
                });
            }
        };

        let parts: Vec<&str> = request_line.split_whitespace().collect();
        if parts.len() < 3 {
            destination.record_finish(false, start_time.elapsed().as_micros() as u64);
            return Err(GatewayError::MalformedRequest {
                reason: "Malformed request line".to_string(),
            });
        }

        let method = parts[0];
        let original_path = parts[1];
        let version = parts[2];

        let rewritten_path = route.rewrite_path(original_path);
        let new_req_line = format!("{method} {rewritten_path} {version}\r\n");

        // Reconstruct modified request headers with gateway metadata
        let mut forward_headers = String::with_capacity(raw_header_bytes.len() + 256);
        forward_headers.push_str(&new_req_line);

        for line in lines {
            if line.is_empty() {
                break;
            }
            let line_lower = line.to_ascii_lowercase();
            if line_lower.starts_with("host:") {
                forward_headers.push_str(&format!("Host: {host_port}\r\n"));
            } else if line_lower.starts_with("connection:") {
                // Strip client connection header
            } else {
                forward_headers.push_str(line);
                forward_headers.push_str("\r\n");
            }
        }

        forward_headers.push_str("Connection: keep-alive\r\n");
        forward_headers.push_str(&format!("X-Forwarded-For: {client_ip}\r\n"));
        forward_headers.push_str(&format!("X-Gateway-RouteId: {}\r\n", route.route_id));
        forward_headers.push_str(&format!(
            "X-Gateway-ClusterId: {}\r\n\r\n",
            route.cluster_id
        ));

        // Send rewritten headers to upstream
        if let Err(e) = upstream.write_all(forward_headers.as_bytes()).await {
            destination.record_finish(false, start_time.elapsed().as_micros() as u64);
            return Err(GatewayError::IoFailure {
                details: format!("Failed to write headers to upstream: {e}"),
            });
        }

        // Stream response from upstream back to client using pool buffer
        let mut buffer = self.buffer_pool.acquire();
        let mut status_code: u16 = 200;
        let mut total_expected: Option<usize> = None;
        let mut total_received: usize = 0;
        let mut first_chunk = true;
        let mut can_reuse = true;

        loop {
            let read_res = timeout(self.timeout_duration, upstream.read(&mut buffer[..])).await;
            match read_res {
                Ok(Ok(0)) => {
                    can_reuse = false;
                    break;
                }
                Ok(Ok(n)) => {
                    total_received += n;
                    if first_chunk {
                        first_chunk = false;
                        if let Ok(first_str) = std::str::from_utf8(&buffer[..n]) {
                            if let Some(status_str) = first_str.split_whitespace().nth(1) {
                                status_code = status_str.parse::<u16>().unwrap_or(200);
                            }
                            if let Some(hdr_end) = first_str.find("\r\n\r\n") {
                                for hdr_line in first_str[..hdr_end].lines() {
                                    let l_low = hdr_line.to_ascii_lowercase();
                                    if l_low.starts_with("content-length:") {
                                        if let Some(len_str) = hdr_line.split(':').nth(1) {
                                            if let Ok(cl) = len_str.trim().parse::<usize>() {
                                                total_expected = Some(hdr_end + 4 + cl);
                                            }
                                        }
                                    } else if l_low.contains("connection: close") {
                                        can_reuse = false;
                                    }
                                }
                            }
                        }
                    }

                    if let Err(e) = client_stream.write_all(&buffer[..n]).await {
                        destination.record_finish(false, start_time.elapsed().as_micros() as u64);
                        return Err(GatewayError::IoFailure {
                            details: format!("Failed to write to client: {e}"),
                        });
                    }

                    if let Some(expected) = total_expected {
                        if total_received >= expected {
                            break;
                        }
                    }
                }
                Ok(Err(e)) => {
                    destination.record_finish(false, start_time.elapsed().as_micros() as u64);
                    return Err(GatewayError::IoFailure {
                        details: format!("Upstream read error: {e}"),
                    });
                }
                Err(_) => {
                    destination.record_finish(false, start_time.elapsed().as_micros() as u64);
                    return Err(GatewayError::UpstreamTimeout {
                        timeout_ms: self.timeout_duration.as_millis() as u64,
                    });
                }
            }
        }

        // Return warm connection back to pool if reusable
        if can_reuse && total_expected.is_some() {
            self.pool.release(host_port.to_string(), upstream).await;
        }

        destination.record_finish(status_code < 500, start_time.elapsed().as_micros() as u64);
        Ok(status_code)
    }
}
