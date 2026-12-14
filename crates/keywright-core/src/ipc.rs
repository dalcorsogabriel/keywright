//! Local API (D-011): JSON-RPC 2.0, one JSON object per line, over a named
//! pipe that only the current Windows user can open.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Method names. Actions (`action.run`) use the same verbs as hotkeys.
pub mod method {
    pub const STATUS: &str = "core.status";
    pub const PAUSE: &str = "core.pause";
    pub const RESUME: &str = "core.resume";
    pub const RELOAD: &str = "config.reload";
    pub const QUIT: &str = "core.quit";
    /// A second launch without arguments asks the running one to show itself.
    pub const SHOW: &str = "core.show";
    pub const RUN_ACTION: &str = "action.run";
}

/// JSON-RPC error codes.
pub mod code {
    pub const PARSE_ERROR: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    /// Application error: the action exists in the plan but is not built yet.
    pub const NOT_AVAILABLE: i64 = -32001;
    /// Application error: e.g. the config file is invalid.
    pub const FAILED: i64 = -32002;
}

/// Longest line accepted, so a misbehaving client cannot exhaust memory.
pub const MAX_LINE: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub jsonrpc: String,
    pub id: Value,
    pub method: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub params: Value,
}

impl Request {
    pub fn new(id: u64, method: &str, params: Value) -> Self {
        Request {
            jsonrpc: "2.0".into(),
            id: json!(id),
            method: method.into(),
            params,
        }
    }

    pub fn to_line(&self) -> String {
        let mut s = serde_json::to_string(self).expect("request serializes");
        s.push('\n');
        s
    }

    /// Parses one line. On failure returns the error response to send back.
    #[allow(clippy::result_large_err)] // the error is the reply itself
    pub fn parse(line: &str) -> Result<Request, Response> {
        if line.len() > MAX_LINE {
            return Err(Response::error(
                Value::Null,
                code::INVALID_REQUEST,
                "request too large",
            ));
        }
        let v: Value = serde_json::from_str(line.trim())
            .map_err(|e| Response::error(Value::Null, code::PARSE_ERROR, &e.to_string()))?;
        let id = v.get("id").cloned().unwrap_or(Value::Null);
        let req: Request = serde_json::from_value(v)
            .map_err(|e| Response::error(id.clone(), code::INVALID_REQUEST, &e.to_string()))?;
        if req.jsonrpc != "2.0" {
            return Err(Response::error(
                id,
                code::INVALID_REQUEST,
                "jsonrpc must be \"2.0\"",
            ));
        }
        Ok(req)
    }

    /// The `name` parameter of `action.run`.
    pub fn action_name(&self) -> Option<&str> {
        self.params.get("name").and_then(Value::as_str)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

impl Response {
    pub fn ok(id: Value, result: Value) -> Self {
        Response {
            jsonrpc: "2.0".into(),
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn error(id: Value, code: i64, message: &str) -> Self {
        Response {
            jsonrpc: "2.0".into(),
            id,
            result: None,
            error: Some(RpcError {
                code,
                message: message.into(),
            }),
        }
    }

    pub fn to_line(&self) -> String {
        let mut s = serde_json::to_string(self).expect("response serializes");
        s.push('\n');
        s
    }

    pub fn parse(line: &str) -> Result<Response, String> {
        serde_json::from_str(line.trim()).map_err(|e| e.to_string())
    }
}

/// What `core.status` returns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    pub paused: bool,
    /// Path of the keys.toml in use, or "built-in defaults".
    pub keys: String,
    /// Last config error (the previous good config stays active).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_error: Option<String>,
    pub portable: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_round_trips_as_one_line() {
        let r = Request::new(7, method::RUN_ACTION, json!({"name": "core.toggle_pause"}));
        let line = r.to_line();
        assert!(line.ends_with('\n') && !line.trim_end().contains('\n'));
        let back = Request::parse(&line).unwrap();
        assert_eq!(back, r);
        assert_eq!(back.action_name(), Some("core.toggle_pause"));
    }

    #[test]
    fn requests_without_params_omit_them() {
        let line = Request::new(1, method::STATUS, Value::Null).to_line();
        assert!(!line.contains("params"));
        assert_eq!(Request::parse(&line).unwrap().params, Value::Null);
    }

    #[test]
    fn garbage_gets_a_parse_error() {
        let e = Request::parse("{not json").unwrap_err();
        assert_eq!(e.error.unwrap().code, code::PARSE_ERROR);
    }

    #[test]
    fn wrong_version_or_shape_is_an_invalid_request_with_the_id_kept() {
        let e = Request::parse(r#"{"jsonrpc":"1.0","id":3,"method":"core.status"}"#).unwrap_err();
        assert_eq!(e.id, json!(3));
        assert_eq!(e.error.unwrap().code, code::INVALID_REQUEST);
        let e = Request::parse(r#"{"jsonrpc":"2.0","id":4}"#).unwrap_err();
        assert_eq!(e.id, json!(4));
    }

    #[test]
    fn oversized_lines_are_refused_before_parsing() {
        let big = format!("{{\"x\":\"{}\"}}", "a".repeat(MAX_LINE));
        assert_eq!(
            Request::parse(&big).unwrap_err().error.unwrap().code,
            code::INVALID_REQUEST
        );
    }

    #[test]
    fn response_round_trips() {
        let ok = Response::ok(json!(1), json!({"paused": true}));
        assert_eq!(Response::parse(&ok.to_line()).unwrap(), ok);
        let err = Response::error(json!(2), code::METHOD_NOT_FOUND, "nope");
        let line = err.to_line();
        assert!(!line.contains("result"));
        assert_eq!(Response::parse(&line).unwrap(), err);
    }
}
