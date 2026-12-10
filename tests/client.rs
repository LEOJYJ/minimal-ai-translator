use minimal_ai_translator::translate::client::{pick_proxy, stream_chat, ClientConfig, TranslateError};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicU64;
fn serve(status: &'static str, body: &'static str) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut buf = [0u8; 1024]; let _ = s.read(&mut buf);
        let _ = s.write_all(format!("HTTP/1.1 {status}\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
    });
    format!("http://{addr}/v1")
}
fn closed_port_base() -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    drop(l);
    format!("http://{addr}/v1")
}
fn cfg(base: String) -> ClientConfig { ClientConfig { base_url: base, api_key: "k".into(), model: "m".into(), temperature: 0.2, proxy: None } }
#[test] fn streams_two_deltas() {
    let body = "data: {\"choices\":[{\"delta\":{\"content\":\"你\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"好\"}}]}\n\ndata: [DONE]\n\n";
    let mut out = String::new();
    stream_chat(&cfg(serve("200 OK", body)), "s", "u", &AtomicU64::new(0), 0, &mut |d| out.push_str(d)).unwrap();
    assert_eq!(out, "你好");
}
#[test] fn maps_status_codes() {
    let mut none = |_: &str| {};
    assert!(matches!(stream_chat(&cfg(serve("401 Unauthorized", "{}")), "s", "u", &AtomicU64::new(0), 0, &mut none), Err(TranslateError::Unauthorized)));
    assert!(matches!(stream_chat(&cfg(serve("429 Too Many Requests", "{}")), "s", "u", &AtomicU64::new(0), 0, &mut none), Err(TranslateError::RateLimited)));
}
#[test] fn user_messages_are_fixed_copy() {
    assert_eq!(TranslateError::Timeout.user_message(), "网络超时");
    assert_eq!(TranslateError::Unauthorized.user_message(), "Key 或地址无效");
    assert_eq!(TranslateError::RateLimited.user_message(), "限流");
    assert_eq!(TranslateError::Network("refused".into()).user_message(), "网络超时");
}
#[test] fn http_error_surfaces_first_body_line() {
    let mut none = |_: &str| {};
    let err = stream_chat(&cfg(serve("500 Internal Server Error", "boom\nsecond line")), "s", "u", &AtomicU64::new(0), 0, &mut none).unwrap_err();
    assert!(matches!(&err, TranslateError::Http(500, _)));
    assert_eq!(err.user_message(), "boom");
}
#[test] fn http_error_without_body_falls_back_to_code() {
    assert_eq!(TranslateError::Http(500, String::new()).user_message(), "HTTP 500");
}
#[test] fn connect_failure_maps_to_timeout_copy() {
    let mut none = |_: &str| {};
    let err = stream_chat(&cfg(closed_port_base()), "s", "u", &AtomicU64::new(0), 0, &mut none).unwrap_err();
    assert!(matches!(err, TranslateError::Network(_)));
    assert_eq!(err.user_message(), "网络超时");
}
#[test] fn pick_proxy_prefers_https_then_http() {
    assert_eq!(pick_proxy("http=1.1.1.1:80;https=2.2.2.2:8443").as_deref(), Some("http://2.2.2.2:8443"));
    assert_eq!(pick_proxy("3.3.3.3:3128").as_deref(), Some("http://3.3.3.3:3128"));
}
