# spicyapi

Rust client for [SpicyAPI](https://spicyapi.ai) — a unified API for image, video, audio, and chat
models with upfront USD quoting and pay-as-you-go execution.

- Platform: <https://spicyapi.ai>
- Documentation: <https://spicyapi.ai/docs>
- Crate docs: <https://docs.rs/spicyapi>
- Support: `support@spicyapi.ai`

## Installation

Add `spicyapi` and `serde_json` to your `Cargo.toml`:

```toml
[dependencies]
spicyapi = "0.1"
serde_json = "1"
```

## Authentication

Export your API key as `SPICY_API_KEY`:

```bash
export SPICY_API_KEY="sk-spicy-..."
```

Only `list_models` (`GET /console/v1/catalog/models`) can be called without a key. All quoting,
task submission, task polling, and chat endpoints send `Authorization: Bearer <SPICY_API_KEY>`.

## Quick Start

```rust
use serde_json::json;
use spicyapi::{
    ChatCompletionRequest, ChatMessage, Client, CreateTaskOptions, CreateTaskRequest, QuoteRequest,
};

fn main() -> spicyapi::Result<()> {
    let client = Client::from_env()?;

    // 1. Inspect the public model catalog
    let catalog = client.list_models(Some("en"))?;
    println!("Available models: {}", catalog.items.len());

    // 2. Price a generation before holding funds
    let input = json!({
        "prompt": "Minimalist brushed aluminum desk lamp in morning light"
    });
    let quote = client.quote(&QuoteRequest::new("bytedance/seedream-5.5/edit", input.clone()))?;
    println!("Quote {}: {} {}", quote.quote_id, quote.estimated_cost, quote.currency);

    // 3. Submit the task pinned to the quote with an idempotency key
    let created = client.create_task_with_options(
        &CreateTaskRequest::new("bytedance/seedream-5.5/edit", input)
            .with_quote(quote.quote_id, quote.estimated_cost),
        &CreateTaskOptions {
            idempotency_key: Some("desk-lamp-render-001".to_string()),
            wait_seconds: Some(15),
            retention_seconds: None,
        },
    )?;

    // 4. Poll task status and outputs
    let record = client.get_task(&created.task_id)?;
    println!("Task {} state: {:?}", record.task_id, record.state);

    // 5. Call an OpenAI-compatible chat model
    let chat = client.chat_completions(&ChatCompletionRequest::new(
        "deepseek/deepseek-v3/chat",
        vec![ChatMessage::user("Summarize SpicyAPI task lifecycle states in one sentence.")],
    ))?;
    if let Some(choice) = chat.choices.first() {
        println!("{:?}", choice.message.content);
    }

    Ok(())
}
```

## Endpoints Covered

| Method | HTTP Route | Auth Required |
| --- | --- | --- |
| `Client::list_models` | `GET /console/v1/catalog/models` | No |
| `Client::quote` | `POST /api/v1/jobs/quote` | Bearer |
| `Client::create_task` / `create_task_with_options` | `POST /api/v1/jobs/createTask` | Bearer |
| `Client::get_task` | `GET /api/v1/jobs/recordInfo` | Bearer |
| `Client::chat_completions` | `POST /v1/chat/completions` | Bearer |

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
cargo package --list
```

## License

MIT — see [LICENSE](LICENSE).
