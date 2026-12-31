use serde_json::Value;

const OPENAPI_TEMPLATE: &str = r#"{
  "openapi": "3.1.0",
  "info": {
    "title": "Keyplate Spooler API",
    "version": "__VERSION__",
    "description": "REST, SSE, Virtual IPP Hold Queue, RBAC Auth, Accounting CSV and Webhook API for Keyplate Prepress Studio.",
    "license": {
      "name": "GNU GPLv3",
      "url": "https://www.gnu.org/licenses/gpl-3.0.html"
    }
  },
  "components": {
    "securitySchemes": {
      "BearerAuth": {
        "type": "http",
        "scheme": "bearer",
        "description": "Session token, user API key, or static KEYPLATE_SPOOLER_TOKEN."
      },
      "KeyplateTokenHeader": {
        "type": "apiKey",
        "in": "header",
        "name": "X-Keyplate-Token"
      }
    }
  },
  "security": [
    { "BearerAuth": [] },
    { "KeyplateTokenHeader": [] }
  ],
  "paths": {
    "/api/health": { "get": { "tags": ["System"], "summary": "Spooler health, queue counters and auth mode" } },
    "/api/openapi.json": { "get": { "tags": ["System"], "summary": "OpenAPI 3.1 specification", "security": [] } },
    "/api/events": { "get": { "tags": ["Real-Time"], "summary": "Server-Sent Events stream (snapshot & job progress)" } },
    "/api/auth/me": { "get": { "tags": ["Auth"], "summary": "Current authenticated user and role" } },
    "/api/auth/bootstrap": { "post": { "tags": ["Auth"], "summary": "Create first Administrator account", "security": [] } },
    "/api/auth/login": { "post": { "tags": ["Auth"], "summary": "Sign in with username and password", "security": [] } },
    "/api/auth/register": { "post": { "tags": ["Auth"], "summary": "Request a new account (pending Admin approval)", "security": [] } },
    "/api/auth/profile": { "put": { "tags": ["Auth"], "summary": "Update own username and display name" } },
    "/api/auth/password": { "put": { "tags": ["Auth"], "summary": "Change own password" } },
    "/api/auth/avatar": { "put": { "tags": ["Auth"], "summary": "Update or remove own profile photo" } },
    "/api/auth/logout": { "post": { "tags": ["Auth"], "summary": "Revoke current session token" } },
    "/api/users": {
      "get": { "tags": ["Users (Admin)"], "summary": "List all users (active and pending)" },
      "post": { "tags": ["Users (Admin)"], "summary": "Create user directly" }
    },
    "/api/users/{id}": { "delete": { "tags": ["Users (Admin)"], "summary": "Delete or reject user" } },
    "/api/users/{id}/approve": { "post": { "tags": ["Users (Admin)"], "summary": "Approve pending user and assign role" } },
    "/api/users/{id}/role": { "patch": { "tags": ["Users (Admin)"], "summary": "Promote or demote user role" } },
    "/api/users/{id}/reset-password": { "post": { "tags": ["Users (Admin)"], "summary": "Generate one-time temporary password" } },
    "/api/users/{id}/api-key": { "post": { "tags": ["Users (Admin)"], "summary": "Generate or rotate user API key" } },
    "/api/jobs": { "get": { "tags": ["Jobs"], "summary": "List all visible jobs in queue" } },
    "/api/jobs/upload": { "post": { "tags": ["Jobs"], "summary": "Upload source PDF/image into Hold Queue" } },
    "/api/jobs/upload-multipart": { "post": { "tags": ["Jobs"], "summary": "Multipart upload for mobile/web clients" } },
    "/api/jobs/submit-direct": { "post": { "tags": ["Jobs"], "summary": "Submit pre-rendered PostScript/PJL payload" } },
    "/api/jobs/clear-printed": { "post": { "tags": ["Jobs"], "summary": "Clear completed jobs from history" } },
    "/api/jobs/{id}": {
      "get": { "tags": ["Jobs"], "summary": "Get job details" },
      "delete": { "tags": ["Jobs"], "summary": "Delete job and files" }
    },
    "/api/jobs/{id}/source": { "get": { "tags": ["Jobs"], "summary": "Download original source PDF/image" } },
    "/api/jobs/{id}/payload": { "post": { "tags": ["Jobs"], "summary": "Attach RIP payload (.ps/.pjl) to a Hold job" } },
    "/api/jobs/{id}/print": { "post": { "tags": ["Jobs"], "summary": "Release job to physical printer queue" } },
    "/api/jobs/{id}/hold": { "post": { "tags": ["Jobs"], "summary": "Return job to Hold/Processed state" } },
    "/api/accounting": { "get": { "tags": ["Accounting"], "summary": "Query print accounting report" } },
    "/api/accounting/export.csv": { "get": { "tags": ["Accounting"], "summary": "Download accounting log as CSV" } },
    "/api/proxy/snmp": { "get": { "tags": ["Network Proxy"], "summary": "Query printer SNMP telemetry via LAN spooler" } },
    "/api/proxy/discover": { "get": { "tags": ["Network Proxy"], "summary": "Discover LAN printers via spooler" } },
    "/api/webhooks": {
      "get": { "tags": ["Webhooks (Admin)"], "summary": "List configured webhook endpoints" },
      "post": { "tags": ["Webhooks (Admin)"], "summary": "Register webhook (job.created, job.printed, job.error)" }
    },
    "/api/webhooks/{id}": { "delete": { "tags": ["Webhooks (Admin)"], "summary": "Delete a webhook endpoint" } },
    "/api/webhooks/{id}/test": { "post": { "tags": ["Webhooks (Admin)"], "summary": "Send a test event to a webhook endpoint" } },
    "/ipp/print": { "post": { "tags": ["Virtual IPP"], "summary": "IPP 1.1/2.0 Virtual Printer -> Hold Queue", "security": [] } },
    "/share-target": { "post": { "tags": ["Mobile PWA"], "summary": "Android Web Share Target -> Hold Queue" } }
  }
}"#;

pub fn build_openapi_spec() -> Value {
    let raw = OPENAPI_TEMPLATE.replace("__VERSION__", env!("CARGO_PKG_VERSION"));
    serde_json::from_str(&raw).expect("OpenAPI JSON statico valido")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openapi_spec_is_valid_3_1_with_core_paths() {
        let spec = build_openapi_spec();
        assert_eq!(spec["openapi"], "3.1.0");
        assert!(spec["paths"]["/api/jobs"].is_object());
        assert!(spec["paths"]["/api/webhooks"].is_object());
        assert!(spec["paths"]["/ipp/print"].is_object());
    }
}