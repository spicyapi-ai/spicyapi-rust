use serde_json::json;
use spicyapi::{
    ChatCompletionRequest, ChatMessage, Client, CreateTaskOptions, CreateTaskRequest, Error,
    QuoteRequest, TaskState,
};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::thread;

struct RecordedRequest {
    method: String,
    target: String,
    headers: HashMap<String, String>,
    body: String,
}

fn spawn_mock_server(
    status: u16,
    extra_headers: Vec<(&'static str, &'static str)>,
    response_body: String,
) -> (String, thread::JoinHandle<RecordedRequest>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    let base_url = format!("http://{addr}");

    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept connection");
        let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));

        let mut request_line = String::new();
        reader.read_line(&mut request_line).expect("request line");
        let parts: Vec<&str> = request_line.split_whitespace().collect();
        let method = parts.first().copied().unwrap_or_default().to_string();
        let target = parts.get(1).copied().unwrap_or_default().to_string();

        let mut headers = HashMap::new();
        let mut content_length = 0usize;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).expect("header line");
            let trimmed = line.trim_end_matches(['\r', '\n']);
            if trimmed.is_empty() {
                break;
            }
            if let Some((name, value)) = trimmed.split_once(':') {
                let key = name.trim().to_ascii_lowercase();
                let val = value.trim().to_string();
                if key == "content-length" {
                    content_length = val.parse().unwrap_or(0);
                }
                headers.insert(key, val);
            }
        }

        let mut body_bytes = vec![0u8; content_length];
        if content_length > 0 {
            reader.read_exact(&mut body_bytes).expect("request body");
        }
        let body = String::from_utf8_lossy(&body_bytes).to_string();

        let reason = match status {
            200 => "OK",
            400 => "Bad Request",
            401 => "Unauthorized",
            402 => "Payment Required",
            404 => "Not Found",
            503 => "Service Unavailable",
            _ => "Status",
        };
        let mut raw = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
            response_body.len()
        );
        for (k, v) in extra_headers {
            raw.push_str(&format!("{k}: {v}\r\n"));
        }
        raw.push_str("\r\n");
        raw.push_str(&response_body);

        stream.write_all(raw.as_bytes()).expect("write response");
        stream.flush().expect("flush response");

        RecordedRequest {
            method,
            target,
            headers,
            body,
        }
    });

    (base_url, handle)
}

#[test]
fn list_models_works_without_api_key() {
    let payload = json!({
        "code": 200,
        "msg": "success",
        "request_id": "req_catalog_1",
        "data": {
            "locale": "en",
            "items": [
                {
                    "model": "bytedance/seedream-5.5/edit",
                    "slug": "bytedance/seedream-5.5/edit",
                    "displayName": "Seedream 5.5",
                    "provider": "ByteDance",
                    "modality": "image",
                    "tasks": ["image-to-image"],
                    "callable": true,
                    "status": "live",
                    "price": { "amount": "0.04", "currency": "USD", "unit": "image" }
                }
            ]
        }
    })
    .to_string();

    let (base_url, handle) = spawn_mock_server(200, vec![], payload);
    let client = Client::builder()
        .base_url(base_url)
        .build()
        .expect("client");

    let catalog = client.list_models(Some("en")).expect("list_models");
    let req = handle.join().expect("server thread");

    assert_eq!(req.method, "GET");
    assert_eq!(req.target, "/console/v1/catalog/models?locale=en");
    assert!(!req.headers.contains_key("authorization"));
    assert_eq!(catalog.locale.as_deref(), Some("en"));
    assert_eq!(catalog.items.len(), 1);
    assert_eq!(catalog.items[0].model, "bytedance/seedream-5.5/edit");
}

#[test]
fn quote_sends_bearer_token_and_parses_usd_quote() {
    let payload = json!({
        "code": 200,
        "msg": "success",
        "request_id": "req_quote_1",
        "data": {
            "quoteId": "qt_abc123",
            "model": "bytedance/seedream-5.5/edit",
            "estimatedCost": "0.0400",
            "maxCharge": "0.0400",
            "currency": "USD",
            "quantity": "1",
            "unit": "image",
            "expiresAt": "2026-12-28T05:00:00Z"
        }
    })
    .to_string();

    let (base_url, handle) = spawn_mock_server(200, vec![], payload);
    let client = Client::builder()
        .api_key("sk-spicy-test")
        .base_url(base_url)
        .build()
        .expect("client");

    let quote = client
        .quote(&QuoteRequest::new(
            "bytedance/seedream-5.5/edit",
            json!({ "prompt": "Minimalist ceramic vase on oak table" }),
        ))
        .expect("quote");
    let req = handle.join().expect("server thread");

    assert_eq!(req.method, "POST");
    assert_eq!(req.target, "/api/v1/jobs/quote");
    assert_eq!(
        req.headers.get("authorization").map(String::as_str),
        Some("Bearer sk-spicy-test")
    );
    assert_eq!(quote.quote_id, "qt_abc123");
    assert_eq!(quote.estimated_cost, "0.0400");
    assert_eq!(quote.currency, "USD");
}

#[test]
fn create_task_with_options_sets_headers_and_wait_query() {
    let payload = json!({
        "code": 200,
        "msg": "success",
        "request_id": "req_task_1",
        "data": {
            "taskId": "tsk_9981",
            "state": "queued",
            "estimatedCost": "0.0400",
            "deadlineAt": "2026-12-28T05:10:00Z"
        }
    })
    .to_string();

    let (base_url, handle) = spawn_mock_server(200, vec![], payload);
    let client = Client::builder()
        .api_key("sk-spicy-test")
        .base_url(base_url)
        .build()
        .expect("client");

    let task_req = CreateTaskRequest::new(
        "bytedance/seedream-5.5/edit",
        json!({ "prompt": "Architectural sketch of a timber pavilion" }),
    )
    .with_quote("qt_abc123", "0.0400");

    let created = client
        .create_task_with_options(
            &task_req,
            &CreateTaskOptions {
                idempotency_key: Some("idem-42".to_string()),
                wait_seconds: Some(15),
                retention_seconds: Some(3600),
            },
        )
        .expect("create_task");
    let req = handle.join().expect("server thread");

    assert_eq!(req.method, "POST");
    assert_eq!(req.target, "/api/v1/jobs/createTask?wait=15");
    assert_eq!(
        req.headers.get("idempotency-key").map(String::as_str),
        Some("idem-42")
    );
    assert_eq!(
        req.headers.get("x-spicy-retention").map(String::as_str),
        Some("3600")
    );
    assert!(req.body.contains("\"quoteId\":\"qt_abc123\""));
    assert_eq!(created.task_id, "tsk_9981");
    assert_eq!(created.state, TaskState::Queued);
    assert!(!created.state.is_terminal());
}

#[test]
fn get_task_parses_terminal_record_and_assets() {
    let payload = json!({
        "code": 200,
        "msg": "success",
        "request_id": "req_record_1",
        "data": {
            "taskId": "tsk_9981",
            "model": "bytedance/seedream-5.5/edit",
            "state": "succeeded",
            "cost": "0.0400",
            "settled": true,
            "createdAt": "2026-12-28T05:00:00Z",
            "completedAt": "2026-12-28T05:00:12Z",
            "output": {
                "assets": [
                    {
                        "key": "outputs/tsk_9981/0.png",
                        "url": "https://cdn.spicyapi.ai/signed/0.png",
                        "mimeType": "image/png"
                    }
                ]
            }
        }
    })
    .to_string();

    let (base_url, handle) = spawn_mock_server(200, vec![], payload);
    let client = Client::builder()
        .api_key("sk-spicy-test")
        .base_url(base_url)
        .build()
        .expect("client");

    let record = client.get_task("tsk_9981").expect("get_task");
    let req = handle.join().expect("server thread");

    assert_eq!(req.method, "GET");
    assert_eq!(req.target, "/api/v1/jobs/recordInfo?taskId=tsk_9981");
    assert!(record.is_terminal());
    assert!(record.settled);
    assert_eq!(record.output.expect("output").assets.len(), 1);
}

#[test]
fn chat_completions_parses_openai_compatible_response() {
    let payload = json!({
        "id": "chatcmpl_123",
        "object": "chat.completion",
        "created": 1766890000,
        "model": "deepseek/deepseek-v3/chat",
        "choices": [
            {
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": "Ready to help."
                },
                "finish_reason": "stop"
            }
        ],
        "usage": {
            "prompt_tokens": 11,
            "completion_tokens": 4,
            "total_tokens": 15
        }
    })
    .to_string();

    let (base_url, handle) =
        spawn_mock_server(200, vec![("X-Spicy-Task-Id", "tsk_chat_7")], payload);
    let client = Client::builder()
        .api_key("sk-spicy-test")
        .base_url(base_url)
        .build()
        .expect("client");

    let chat_req = ChatCompletionRequest::new(
        "deepseek/deepseek-v3/chat",
        vec![ChatMessage::user("Say hello")],
    );
    let resp = client
        .chat_completions_with_idempotency(&chat_req, "chat-idem-1")
        .expect("chat_completions");
    let req = handle.join().expect("server thread");

    assert_eq!(req.method, "POST");
    assert_eq!(req.target, "/v1/chat/completions");
    assert_eq!(
        req.headers.get("idempotency-key").map(String::as_str),
        Some("chat-idem-1")
    );
    assert_eq!(resp.id, "chatcmpl_123");
    assert_eq!(resp.task_id.as_deref(), Some("tsk_chat_7"));
    assert_eq!(
        resp.choices[0].message.content.as_deref(),
        Some("Ready to help.")
    );
    assert_eq!(resp.usage.expect("usage").total_tokens, 15);
}

#[test]
fn api_errors_preserve_status_code_and_request_id() {
    let payload = json!({
        "code": 40201,
        "msg": "Insufficient account balance",
        "request_id": "req_err_402"
    })
    .to_string();

    let (base_url, _handle) = spawn_mock_server(402, vec![], payload);
    let client = Client::builder()
        .api_key("sk-spicy-test")
        .base_url(base_url)
        .build()
        .expect("client");

    let err = client
        .quote(&QuoteRequest::new("example/model", json!({})))
        .expect_err("should fail with 402");

    match err {
        Error::Api {
            status,
            code,
            message,
            request_id,
        } => {
            assert_eq!(status, 402);
            assert_eq!(code.as_deref(), Some("40201"));
            assert_eq!(message, "Insufficient account balance");
            assert_eq!(request_id.as_deref(), Some("req_err_402"));
        }
        other => panic!("expected Error::Api, got {other:?}"),
    }
}

#[test]
fn missing_api_key_fails_before_network_call() {
    let client = Client::builder()
        .base_url("http://127.0.0.1:9")
        .build()
        .expect("client");
    let err = client
        .get_task("tsk_1")
        .expect_err("should require api key");
    assert!(matches!(err, Error::Config(_)));
}

fn mock_client(status: u16, body: String) -> (Client, thread::JoinHandle<RecordedRequest>) {
    let (url, server) = spawn_mock_server(status, vec![], body);
    let client = Client::builder()
        .api_key("fixture-key")
        .base_url(url)
        .build()
        .unwrap();
    (client, server)
}

#[test]
fn client_and_builder_debug_do_not_expose_credentials() {
    let builder = Client::builder().api_key("fixture-key");
    assert!(!format!("{builder:?}").contains("fixture-key"));
    let client = builder.build().unwrap();
    assert!(!format!("{client:?}").contains("fixture-key"));
}

#[test]
fn error_envelope_redacts_echoed_key_in_all_diagnostics() {
    let (client, server) = mock_client(
        401,
        json!({
            "code":40101,"msg":"invalid Bearer fixture-key","request_id":"req-fixture-key"
        })
        .to_string(),
    );
    let err = client.get_task("t").unwrap_err();
    server.join().unwrap();
    assert!(!format!("{err:?} {err}").contains("fixture-key"));
    assert!(
        matches!(err, Error::Api{status:401,code: Some(code), message, request_id: Some(id)}
        if code=="40101" && message.contains("invalid") && id.starts_with("req-"))
    );
}

#[test]
fn chat_error_preserves_numeric_code_on_service_failure() {
    let (client, server) = mock_client(
        503,
        json!({
            "error":{"code":50302,"message":"try later fixture-key"},"request_id":"req-5"
        })
        .to_string(),
    );
    let err = client
        .chat_completions(&ChatCompletionRequest::new(
            "m",
            vec![ChatMessage::user("hi")],
        ))
        .unwrap_err();
    server.join().unwrap();
    assert!(!err.to_string().contains("fixture-key"));
    assert!(
        matches!(err, Error::Api{status:503, code:Some(code), request_id:Some(id), ..}
        if code=="50302" && id=="req-5")
    );
}

#[test]
fn malformed_gateway_reply_is_redacted() {
    let (client, server) = mock_client(502, "Bad gateway: fixture-key".into());
    let err = client.list_models(None).unwrap_err();
    server.join().unwrap();
    assert!(matches!(
        err,
        Error::Api {
            status: 502,
            code: None,
            ..
        }
    ));
    assert!(!err.to_string().contains("fixture-key"));
}

#[test]
fn business_failure_is_not_decoded_as_a_successful_task() {
    let (client, server) = mock_client(
        200,
        json!({
            "code":40901,"msg":"Price changed","request_id":"r-2","data":{"reason":"refresh_quote"}
        })
        .to_string(),
    );
    let err = client
        .create_task(&CreateTaskRequest::new("m", json!({})))
        .unwrap_err();
    server.join().unwrap();
    assert!(
        matches!(err, Error::Api{status:200,code:Some(code),request_id:Some(id),..}
        if code=="40901" && id=="r-2")
    );
}

#[test]
fn rejected_costs_never_reach_the_transport() {
    let client = Client::builder()
        .api_key("fixture-key")
        .base_url("http://127.0.0.1:9")
        .build()
        .unwrap();
    for bad in [
        "",
        "-1",
        "+2",
        "NaN",
        "1e-4",
        "1.",
        ".1",
        " 1",
        "0.1234567890",
        "1.2.3",
    ] {
        let req = CreateTaskRequest::new("m", json!({})).with_quote("q", bad);
        assert!(
            matches!(client.create_task(&req), Err(Error::Config(_))),
            "{bad}"
        );
    }
    let req = CreateTaskRequest::new("m", json!({})).with_quote("   ", "0");
    assert!(matches!(client.create_task(&req), Err(Error::Config(_))));
}

#[test]
fn nano_usd_is_sent_verbatim_without_float_conversion() {
    let (client, server) = mock_client(
        202,
        json!({"code":200,"data":{
            "taskId":"t","state":"queued","estimatedCost":"0.000000001","deadlineAt":"later"
        }})
        .to_string(),
    );
    let task = CreateTaskRequest::new("m", json!({})).with_quote("q", "0.000000001");
    client.create_task(&task).unwrap();
    let sent: serde_json::Value = serde_json::from_str(&server.join().unwrap().body).unwrap();
    assert_eq!(sent["expectedCost"], "0.000000001");
    assert_eq!(sent["quoteId"], "q");
}

#[test]
fn quote_rejects_wrong_currency_and_non_decimal_amounts() {
    for (field, bad) in [
        ("currency", "EUR"),
        ("maxCharge", "-2"),
        ("estimatedCost", "NaN"),
        ("quoteId", " "),
        ("expectedCharge", "1e-3"),
    ] {
        let mut data = json!({"quoteId":"q","model":"m","currency":"USD","estimatedCost":"1.00",
            "maxCharge":"1.00","unit":"image","quantity":"1","expiresAt":"later"});
        data[field] = json!(bad);
        let (client, server) = mock_client(200, json!({"code":200,"data":data}).to_string());
        assert!(matches!(
            client.quote(&QuoteRequest::new("m", json!({}))),
            Err(Error::InvalidResponse(_))
        ));
        server.join().unwrap();
    }
}

#[test]
fn poll_encodes_task_id_and_preserves_base_path() {
    let (url,server)=spawn_mock_server(200,vec![],json!({"code":200,"data":{
        "taskId":"a/b &+?","model":"m","state":"delayed","cost":"0","settled":false,"createdAt":"now"
    }}).to_string());
    let client = Client::builder()
        .api_key("fixture-key")
        .base_url(format!(" {url}/proxy/// "))
        .build()
        .unwrap();
    let record = client.get_task(" a/b &+? ").unwrap();
    assert_eq!(record.state, TaskState::Unknown);
    assert!(!record.is_terminal());
    assert_eq!(
        server.join().unwrap().target,
        "/proxy/api/v1/jobs/recordInfo?taskId=a%2Fb%20%26%2B%3F"
    );
    assert!(TaskState::Canceled.is_terminal());
    assert!(TaskState::Expired.is_terminal());
}

#[test]
fn ambiguous_urls_and_zero_timeout_are_rejected_locally() {
    for url in [
        "https://",
        "https://bad host",
        "https://fixture-key@example.test",
        "https://example.test/?q=1",
        "https://example.test/#frag",
    ] {
        let err = Client::builder().base_url(url).build().unwrap_err();
        assert!(matches!(err, Error::Config(_)));
        assert!(!err.to_string().contains("fixture-key"));
    }
    assert!(matches!(
        Client::builder().timeout(std::time::Duration::ZERO).build(),
        Err(Error::Config(_))
    ));
}

#[test]
fn read_timeout_returns_a_transport_error() {
    // A listening socket completes the handshake but never supplies a response.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = Client::builder()
        .api_key("fixture-key")
        .base_url(format!("http://{}", listener.local_addr().unwrap()))
        .timeout(std::time::Duration::from_millis(80))
        .build()
        .unwrap();
    let err = client.get_task("t").unwrap_err();
    assert!(matches!(err, Error::Http(_)));
    assert!(!err.to_string().contains("fixture-key"));
}
