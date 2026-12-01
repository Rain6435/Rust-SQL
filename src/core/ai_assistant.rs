//! Optional, disabled-by-default BYOK / local AI SQL assistant (OpenAI-compatible,
//! Anthropic, and Ollama) sending ONLY schema metadata (never row data or credentials)
//! and returning editor drafts (never auto-executing) (Issue #49).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fmt;

/// Supported AI inference backends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum AiProviderKind {
    /// OpenAI-compatible `/v1/chat/completions` endpoint.
    #[default]
    OpenAiCompatible,
    /// Anthropic `/v1/messages` endpoint.
    Anthropic,
    /// Local Ollama `/api/chat` endpoint (`http://127.0.0.1:11434`).
    Ollama,
}

/// Configuration for the optional AI SQL assistant (disabled by default).
#[derive(Clone, Serialize, Deserialize)]
pub struct AiAssistantConfig {
    /// Must be explicitly enabled by the user.
    pub enabled: bool,
    /// Provider protocol.
    pub provider: AiProviderKind,
    /// Base URL (e.g. `https://api.openai.com`, `https://api.anthropic.com`, `http://127.0.0.1:11434`).
    pub endpoint: String,
    /// Model identifier (e.g. `gpt-4o-mini`, `claude-3-5-sonnet-latest`, `llama3.1`).
    pub model: String,
    /// Optional user-provided API key (never serialized to disk or logged).
    #[serde(skip)]
    pub api_key: String,
    /// Whether to include schema metadata (table/column names and types only).
    pub include_schema_metadata: bool,
}

impl Default for AiAssistantConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: AiProviderKind::Ollama,
            endpoint: "http://127.0.0.1:11434".to_string(),
            model: "llama3.1".to_string(),
            api_key: String::new(),
            include_schema_metadata: true,
        }
    }
}

impl fmt::Debug for AiAssistantConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AiAssistantConfig")
            .field("enabled", &self.enabled)
            .field("provider", &self.provider)
            .field("endpoint", &self.endpoint)
            .field("model", &self.model)
            .field("api_key", &"<redacted>")
            .field("include_schema_metadata", &self.include_schema_metadata)
            .finish()
    }
}

/// Pure schema metadata summary (table names, column names, and column types ONLY).
/// Structurally carries no row data and no credentials.
#[derive(Debug, Clone, Default)]
pub struct SchemaContextSummary {
    /// `(table_name, [(column_name, data_type)])`.
    pub tables: Vec<(String, Vec<(String, String)>)>,
}

impl SchemaContextSummary {
    /// Formats the schema metadata compactly for an LLM system prompt.
    pub fn format_for_prompt(&self) -> String {
        let mut lines = Vec::new();
        for (table, cols) in &self.tables {
            if cols.is_empty() {
                lines.push(format!("- {table}"));
            } else {
                let col_list: Vec<String> = cols
                    .iter()
                    .map(|(c, t)| {
                        if t.is_empty() {
                            c.clone()
                        } else {
                            format!("{c} ({t})")
                        }
                    })
                    .collect();
                lines.push(format!("- {table}: {}", col_list.join(", ")));
            }
        }
        lines.join("\n")
    }
}

/// Supported AI assistant actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiTask {
    /// Generate a SQL draft from a natural language description.
    GenerateSql {
        /// Natural language request.
        prompt: String,
    },
    /// Explain a database error and suggest a corrected SQL draft.
    ExplainError {
        /// Original SQL that errored.
        sql: String,
        /// Error message returned by the database.
        error: String,
    },
    /// Explain and suggest optimizations for an existing SQL query.
    ExplainOptimize {
        /// SQL query to analyze.
        sql: String,
    },
}

/// Builds `(system_prompt, user_prompt)` for `task`, including only schema metadata when provided.
pub fn build_prompt(
    dialect: &str,
    schema: Option<&SchemaContextSummary>,
    task: &AiTask,
) -> (String, String) {
    let mut system = format!(
        "You are an expert {dialect} SQL assistant. Return concise, accurate SQL drafts. \
         Never assume access to row data."
    );
    if let Some(sc) = schema {
        let formatted = sc.format_for_prompt();
        if !formatted.is_empty() {
            system.push_str("\n\nAvailable schema metadata (tables and columns only):\n");
            system.push_str(&formatted);
        }
    }
    let user = match task {
        AiTask::GenerateSql { prompt } => {
            format!("Write a {dialect} SQL query for the following request:\n{prompt}")
        }
        AiTask::ExplainError { sql, error } => format!(
            "Explain why this {dialect} SQL query failed and provide a corrected SQL draft:\n\
             SQL:\n{sql}\n\nError:\n{error}"
        ),
        AiTask::ExplainOptimize { sql } => format!(
            "Explain what this {dialect} SQL query does and suggest performance/index optimizations:\n\
             SQL:\n{sql}"
        ),
    };
    (system, user)
}

/// Builds the provider-specific `(url, json_body)` request payload.
pub fn build_request_payload(cfg: &AiAssistantConfig, system: &str, user: &str) -> (String, Value) {
    let base = cfg.endpoint.trim_end_matches('/');
    match cfg.provider {
        AiProviderKind::OpenAiCompatible => (
            format!("{base}/v1/chat/completions"),
            json!({
                "model": cfg.model,
                "messages": [
                    { "role": "system", "content": system },
                    { "role": "user", "content": user }
                ],
                "temperature": 0.1
            }),
        ),
        AiProviderKind::Anthropic => (
            format!("{base}/v1/messages"),
            json!({
                "model": cfg.model,
                "max_tokens": 1024,
                "system": system,
                "messages": [
                    { "role": "user", "content": user }
                ]
            }),
        ),
        AiProviderKind::Ollama => (
            format!("{base}/api/chat"),
            json!({
                "model": cfg.model,
                "stream": false,
                "messages": [
                    { "role": "system", "content": system },
                    { "role": "user", "content": user }
                ]
            }),
        ),
    }
}

/// Extracts the assistant text from a provider JSON response.
pub fn extract_response_text(provider: &AiProviderKind, body: &Value) -> Result<String, String> {
    let text = match provider {
        AiProviderKind::OpenAiCompatible => body
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str()),
        AiProviderKind::Anthropic => body.pointer("/content/0/text").and_then(|v| v.as_str()),
        AiProviderKind::Ollama => body.pointer("/message/content").and_then(|v| v.as_str()),
    };
    text.map(str::to_string)
        .ok_or_else(|| "AI response did not contain assistant text".to_string())
}

/// Extracts a clean SQL draft from a response, stripping markdown ` ```sql ` code fences if present.
pub fn extract_sql_draft(response: &str) -> String {
    if let Some(start) = response.find("```") {
        let after = &response[start + 3..];
        let after_lang = after.find('\n').map(|nl| &after[nl + 1..]).unwrap_or(after);
        if let Some(end) = after_lang.find("```") {
            return after_lang[..end].trim().to_string();
        }
    }
    response.trim().to_string()
}

/// Executes an AI assistant request asynchronously. Rejects if `cfg.enabled` is false.
pub async fn run_ai_task(
    cfg: &AiAssistantConfig,
    dialect: &str,
    schema: Option<&SchemaContextSummary>,
    task: &AiTask,
) -> Result<String, String> {
    if !cfg.enabled {
        return Err("AI SQL Assistant is disabled. Enable it first in the AI panel.".to_string());
    }
    let effective_schema = cfg.include_schema_metadata.then_some(schema).flatten();
    let (system, user) = build_prompt(dialect, effective_schema, task);
    let (url, payload) = build_request_payload(cfg, &system, &user);

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let mut req = client.post(&url).json(&payload);
    if !cfg.api_key.trim().is_empty() {
        match cfg.provider {
            AiProviderKind::Anthropic => {
                req = req
                    .header("x-api-key", cfg.api_key.trim())
                    .header("anthropic-version", "2023-06-01");
            }
            AiProviderKind::OpenAiCompatible | AiProviderKind::Ollama => {
                req = req.bearer_auth(cfg.api_key.trim());
            }
        }
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("AI request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("AI endpoint returned HTTP {}", resp.status()));
    }
    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid AI JSON response: {e}"))?;
    extract_response_text(&cfg.provider, &json)
}
