//! Tests for Issue #49: optional disabled-by-default BYOK / local AI SQL assistant.

use rust_sql::core::ai_assistant::{
    build_prompt, build_request_payload, extract_response_text, extract_sql_draft, run_ai_task,
    AiAssistantConfig, AiProviderKind, AiTask, SchemaContextSummary,
};
use serde_json::json;

#[test]
fn ai_assistant_is_disabled_by_default_and_redacts_api_key() {
    let mut cfg = AiAssistantConfig::default();
    assert!(!cfg.enabled);
    cfg.api_key = "sk-secret-key-123".into();
    let dbg = format!("{cfg:?}");
    assert!(!dbg.contains("sk-secret-key-123"));
    assert!(dbg.contains("<redacted>"));
}

#[tokio::test]
async fn ai_assistant_refuses_requests_when_disabled() {
    let cfg = AiAssistantConfig::default();
    let res = run_ai_task(
        &cfg,
        "postgresql",
        None,
        &AiTask::GenerateSql {
            prompt: "list users".into(),
        },
    )
    .await;
    assert!(res.is_err());
    assert!(res.unwrap_err().contains("disabled"));
}

#[test]
fn ai_prompts_and_provider_payloads_carry_only_schema_metadata_and_extract_sql() {
    let schema = SchemaContextSummary {
        tables: vec![(
            "orders".into(),
            vec![
                ("id".into(), "bigint".into()),
                ("total".into(), "numeric".into()),
            ],
        )],
    };
    let (sys, usr) = build_prompt(
        "postgresql",
        Some(&schema),
        &AiTask::ExplainOptimize {
            sql: "SELECT * FROM orders".into(),
        },
    );
    assert!(sys.contains("orders: id (bigint), total (numeric)"));
    assert!(usr.contains("SELECT * FROM orders"));

    let mut cfg = AiAssistantConfig {
        enabled: true,
        provider: AiProviderKind::OpenAiCompatible,
        endpoint: "https://api.openai.com/".into(),
        model: "gpt-4o-mini".into(),
        api_key: String::new(),
        include_schema_metadata: true,
    };
    let (url, body) = build_request_payload(&cfg, &sys, &usr);
    assert_eq!(url, "https://api.openai.com/v1/chat/completions");
    assert_eq!(body["model"], "gpt-4o-mini");

    cfg.provider = AiProviderKind::Anthropic;
    cfg.endpoint = "https://api.anthropic.com".into();
    let (a_url, _) = build_request_payload(&cfg, &sys, &usr);
    assert_eq!(a_url, "https://api.anthropic.com/v1/messages");

    cfg.provider = AiProviderKind::Ollama;
    cfg.endpoint = "http://127.0.0.1:11434".into();
    let (o_url, _) = build_request_payload(&cfg, &sys, &usr);
    assert_eq!(o_url, "http://127.0.0.1:11434/api/chat");

    let text = extract_response_text(
        &AiProviderKind::Ollama,
        &json!({"message": {"content": "```sql\nSELECT id FROM orders LIMIT 10;\n```"}}),
    )
    .unwrap();
    assert_eq!(extract_sql_draft(&text), "SELECT id FROM orders LIMIT 10;");
}
