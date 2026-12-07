use rmcp::{
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ListToolsResult,
        PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
    },
    service::{RequestContext, RoleServer},
    transport::stdio,
    ErrorData, ServerHandler, ServiceExt,
};
use serde_json::{json, Value};
use std::{path::PathBuf, time::Duration};
use uuid::Uuid;

struct Stdio {
    client: reqwest::Client,
    id: Uuid,
    tools: Vec<Tool>,
}

fn is_valid_token(token: &str) -> bool {
    token.len() == 64
        && token
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn read_bridge_address(path: &std::path::Path) -> Result<(u16, String), &'static str> {
    let unavailable = "Open AnyTerm and enable local MCP clients under Agents → Client access.";
    match std::fs::read_to_string(path.join("mcp-discovery.json")) {
        Ok(raw) => {
            let record: Value = serde_json::from_str(&raw).map_err(|_| unavailable)?;
            let port = record
                .get("port")
                .and_then(Value::as_u64)
                .and_then(|value| u16::try_from(value).ok())
                .filter(|&port| port > 0)
                .ok_or(unavailable)?;
            let token = record
                .get("token")
                .and_then(Value::as_str)
                .filter(|token| is_valid_token(token))
                .map(str::to_owned)
                .ok_or(unavailable)?;
            Ok((port, token))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let port = std::fs::read_to_string(path.join("mcp-port"))
                .ok()
                .and_then(|raw| raw.trim().parse::<u16>().ok())
                .filter(|&port| port > 0)
                .ok_or(unavailable)?;
            let token = std::fs::read_to_string(path.join("mcp-token"))
                .ok()
                .map(|raw| raw.trim().to_owned())
                .filter(|token| is_valid_token(token))
                .ok_or(unavailable)?;
            Ok((port, token))
        }
        Err(_) => Err(unavailable),
    }
}

fn bridge_address() -> Result<(u16, String), &'static str> {
    let path = std::env::var_os("ANYTERM_MCP_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| dirs::data_dir().map(|dir| dir.join("club.geekfun.anyterm")))
        .ok_or("Unable to locate AnyTerm's app data directory.")?;
    read_bridge_address(&path)
}

fn error(message: impl Into<String>) -> CallToolResponse {
    CallToolResult::error(vec![ContentBlock::text(message)]).into()
}

impl ServerHandler for Stdio {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "AnyTerm handles SSH access locally. Enable local MCP clients and grant host access in the desktop app.",
        )
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.tools.clone()))
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.tools.iter().find(|tool| tool.name == name).cloned()
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        if self.get_tool(&request.name).is_none() {
            return Err(ErrorData::invalid_params("Unknown AnyTerm tool.", None));
        }
        let (port, token) = match bridge_address() {
            Ok(bridge) => bridge,
            Err(message) => return Ok(error(message)),
        };
        let mut arguments = request.arguments.unwrap_or_default();
        let connection_id = arguments.remove("connection_id");
        let client = context
            .peer
            .peer_info()
            .map(|info| {
                info.client_info
                    .name
                    .chars()
                    .filter(char::is_ascii_graphic)
                    .take(48)
                    .collect::<String>()
            })
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "AnyTerm MCP".into());
        let result = self
            .client
            .post(format!("http://127.0.0.1:{port}/invoke"))
            .bearer_auth(token)
            .header("X-Data-Studio-Session", self.id.to_string())
            .header("X-Data-Studio-Client", client)
            .json(&json!({"name":request.name,"connection_id":connection_id,"args":arguments}))
            .send()
            .await;
        let Ok(response) = result else {
            return Ok(error("The AnyTerm MCP bridge did not respond."));
        };
        let Ok(result) = response.json::<Value>().await else {
            return Ok(error(
                "The AnyTerm MCP bridge returned an invalid response.",
            ));
        };
        if result["status"] == 200 {
            Ok(
                CallToolResult::success(vec![ContentBlock::text(result["data"].to_string())])
                    .into(),
            )
        } else {
            Ok(error(
                result["message"]
                    .as_str()
                    .unwrap_or("AnyTerm refused the request."),
            ))
        }
    }
}

pub(crate) async fn serve() -> Result<(), Box<dyn std::error::Error>> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(45))
        .build()?;
    let tools = crate::mcp_bridge::catalog()
        .into_iter()
        .map(|definition| {
            let risk = definition["metadata"]["riskLevel"]
                .as_str()
                .unwrap_or_default();
            let mut tool = serde_json::from_value::<Tool>(definition.clone())?;
            tool.annotations = Some(ToolAnnotations::from_raw(
                None,
                Some(risk == "safe"),
                Some(risk == "destructive"),
                Some(risk == "safe"),
                Some(risk != "safe"),
            ));
            Ok::<_, serde_json::Error>(tool)
        })
        .collect::<Result<_, _>>()?;
    let server = Stdio {
        client,
        tools,
        id: Uuid::new_v4(),
    }
    .serve(stdio())
    .await?;
    server.waiting().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("anyterm-mcp-stdio-{label}-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn read_bridge_address_prefers_atomic_discovery_record() {
        let dir = temp_dir("atomic");
        let token = "a".repeat(64);
        std::fs::write(
            dir.join("mcp-discovery.json"),
            format!(r#"{{"port":9140,"token":"{token}"}}"#),
        )
        .unwrap();
        std::fs::write(dir.join("mcp-port"), "9141").unwrap();
        std::fs::write(dir.join("mcp-token"), "b".repeat(64)).unwrap();

        assert_eq!(read_bridge_address(&dir), Ok((9140, token)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_bridge_address_fails_closed_on_corrupt_discovery_record() {
        let dir = temp_dir("corrupt");
        std::fs::write(dir.join("mcp-discovery.json"), "{not-json").unwrap();
        std::fs::write(dir.join("mcp-port"), "9141").unwrap();
        std::fs::write(dir.join("mcp-token"), "b".repeat(64)).unwrap();

        assert!(read_bridge_address(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_bridge_address_falls_back_to_legacy_split_files_when_record_missing() {
        let dir = temp_dir("legacy");
        let token = "c".repeat(64);
        std::fs::write(dir.join("mcp-port"), "9142\n").unwrap();
        std::fs::write(dir.join("mcp-token"), format!("{token}\n")).unwrap();

        assert_eq!(read_bridge_address(&dir), Ok((9142, token)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
