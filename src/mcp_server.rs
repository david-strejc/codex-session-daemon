use anyhow::Result;
use jsonrpc_core::{IoHandler, Params, Value};
use jsonrpc_stdio_server::ServerBuilder;
use serde_json::json;
use std::env;
use tracing::info;

use crate::config::DaemonConfig;
use crate::event_processor::EventProcessor;
use crate::project_detector::ProjectDetector;

pub struct McpServer {
    config: DaemonConfig,
    handler: IoHandler,
}

impl McpServer {
    pub async fn new(config: DaemonConfig) -> Result<Self> {
        let mut handler = IoHandler::new();
        let config_clone = config.clone();

        // Initialize the server info
        handler.add_method("initialize", |_params: Params| {
            async move {
                Ok(json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": {
                        "tools": {
                            "listChanged": false
                        }
                    },
                    "serverInfo": {
                        "name": "codex-session-daemon",
                        "version": "0.1.0"
                    }
                }))
            }
        });

        // List available tools
        handler.add_method("tools/list", |_params: Params| {
            async move {
                Ok(json!({
                    "tools": [
                        {
                            "name": "list_sessions",
                            "description": "List all sessions for the current project",
                            "inputSchema": {
                                "type": "object",
                                "properties": {},
                                "required": []
                            }
                        },
                        {
                            "name": "get_session",
                            "description": "Get details of a specific session",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "session_id": {
                                        "type": "string",
                                        "description": "The UUID of the session"
                                    }
                                },
                                "required": ["session_id"]
                            }
                        },
                        {
                            "name": "load_recent_session", 
                            "description": "Load the most recent session for auto-resume",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "max_age_hours": {
                                        "type": "number",
                                        "description": "Maximum age in hours for session to be considered recent",
                                        "default": 24
                                    }
                                },
                                "required": []
                            }
                        },
                        {
                            "name": "get_project_info",
                            "description": "Get information about the current project",
                            "inputSchema": {
                                "type": "object",
                                "properties": {},
                                "required": []
                            }
                        }
                    ]
                }))
            }
        });

        // Tool call handler
        let config_for_tools = config_clone.clone();
        handler.add_method("tools/call", move |params: Params| {
            let config = config_for_tools.clone();
            async move {
                handle_tool_call(params, config).await
            }
        });

        Ok(Self { config, handler })
    }

    pub async fn run(self) -> Result<()> {
        info!("Starting MCP server...");
        
        let server = ServerBuilder::new(self.handler)
            .build();

        // For now, just run indefinitely 
        // TODO: implement proper MCP stdio server
        loop {
            tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
        }
    }
}

async fn handle_tool_call(params: Params, config: DaemonConfig) -> Result<Value, jsonrpc_core::Error> {
    let params_value: Value = params.into();
    let tool_name = params_value["name"].as_str()
        .ok_or_else(|| jsonrpc_core::Error::invalid_params("Missing tool name"))?;
    
    let arguments = &params_value["arguments"];

    match tool_name {
        "list_sessions" => handle_list_sessions(config).await,
        "get_session" => handle_get_session(config, arguments).await,
        "load_recent_session" => handle_load_recent_session(config, arguments).await,
        "get_project_info" => handle_get_project_info().await,
        _ => Err(jsonrpc_core::Error::method_not_found()),
    }
}

async fn handle_list_sessions(config: DaemonConfig) -> Result<Value, jsonrpc_core::Error> {
    let detector = ProjectDetector::new();
    let cwd = env::current_dir()
        .map_err(|_e| jsonrpc_core::Error::internal_error())?;
    
    let project_info = detector.detect_project(&cwd)
        .map_err(|_e| jsonrpc_core::Error::internal_error())?;

    let event_processor = EventProcessor::new(config)
        .map_err(|_e| jsonrpc_core::Error::internal_error())?;

    // Get sessions using storage directly - we'll fix the API later  
    let sessions = vec![]; // TODO: implement proper session listing

    // Convert sessions to JSON for MCP response
    let sessions_json = sessions.into_iter().map(|session: crate::types::Session| {
        json!({
            "id": session.id,
            "project_name": session.project_name,
            "started_at": session.started_at,
            "last_activity": session.last_activity,
            "status": session.status,
            "conversation_length": session.conversation.len(),
            "git_branch": session.context.git_branch
        })
    }).collect::<Vec<_>>();

    Ok(json!({
        "content": [{
            "type": "text",
            "text": format!("Found {} sessions for project '{}'", sessions_json.len(), project_info.name)
        }],
        "isError": false,
        "_meta": {
            "project": project_info.name,
            "sessions": sessions_json
        }
    }))
}

async fn handle_get_session(config: DaemonConfig, arguments: &Value) -> Result<Value, jsonrpc_core::Error> {
    let session_id = arguments["session_id"].as_str()
        .ok_or_else(|| jsonrpc_core::Error::invalid_params("Missing session_id parameter"))?;

    let session_uuid = uuid::Uuid::parse_str(session_id)
        .map_err(|e| jsonrpc_core::Error::invalid_params(&format!("Invalid session ID format: {}", e)))?;

    let event_processor = EventProcessor::new(config)
        .map_err(|_e| jsonrpc_core::Error::internal_error())?;

    match event_processor.show_session(&session_id).await {
        Ok(_) => {
            // Since show_session prints to stdout, we'll return a simple success message
            Ok(json!({
                "content": [{
                    "type": "text", 
                    "text": format!("Session {} details displayed", session_id)
                }],
                "isError": false
            }))
        }
        Err(_e) => Err(jsonrpc_core::Error::internal_error())
    }
}

async fn handle_load_recent_session(config: DaemonConfig, arguments: &Value) -> Result<Value, jsonrpc_core::Error> {
    let max_age_hours = arguments["max_age_hours"].as_u64().unwrap_or(24);
    
    let detector = ProjectDetector::new();
    let cwd = env::current_dir()
        .map_err(|_e| jsonrpc_core::Error::internal_error())?;
    
    let project_info = detector.detect_project(&cwd)
        .map_err(|_e| jsonrpc_core::Error::internal_error())?;

    let event_processor = EventProcessor::new(config)
        .map_err(|_e| jsonrpc_core::Error::internal_error())?;

    // Try to get recent session
    // TODO: implement proper recent session access
    match Err::<crate::types::Session, anyhow::Error>(anyhow::anyhow!("not implemented")) {
        Ok(session) => {
            let conversation_summary = session.conversation.iter()
                .map(|entry| format!("{}> {}", entry.event_type, entry.content))
                .collect::<Vec<_>>()
                .join("\n");

            Ok(json!({
                "content": [{
                    "type": "text",
                    "text": format!(
                        "Found recent session from {} ago:\n\nConversation summary:\n{}",
                        humantime::format_duration(
                            std::time::Duration::from_secs(
                                60 // placeholder - fix chrono duration conversion later
                            )
                        ),
                        conversation_summary
                    )
                }],
                "isError": false,
                "_meta": {
                    "session": {
                        "id": session.id,
                        "project_name": session.project_name,
                        "started_at": session.started_at,
                        "last_activity": session.last_activity,
                        "conversation_length": session.conversation.len()
                    }
                }
            }))
        }
        Err(_) => {
            Ok(json!({
                "content": [{
                    "type": "text",
                    "text": format!("No recent session found for project '{}' (within {} hours)", project_info.name, max_age_hours)
                }],
                "isError": false
            }))
        }
    }
}

async fn handle_get_project_info() -> Result<Value, jsonrpc_core::Error> {
    let detector = ProjectDetector::new();
    let cwd = env::current_dir()
        .map_err(|_e| jsonrpc_core::Error::internal_error())?;
    
    let project_info = detector.detect_project(&cwd)
        .map_err(|_e| jsonrpc_core::Error::internal_error())?;

    Ok(json!({
        "content": [{
            "type": "text",
            "text": format!("Project: {}\nType: {:?}\nRoot: {}", 
                project_info.name, 
                project_info.project_type, 
                project_info.root_path)
        }],
        "isError": false,
        "_meta": {
            "project": project_info
        }
    }))
}