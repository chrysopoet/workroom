//! The JSON Schema of every `--json` output, as `workroom schema` prints them. They are written here,
//! next to the printers in `output.rs`, and the tests check real output against them. No command
//! reads input, so the document has no input part.

use serde_json::{json, Value as Json};

use crate::error::CODES;

/// The whole document: the shared definitions, and one schema per output.
pub fn document() -> Json {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "workroom JSON interface",
        "description": "Every --json output of workroom. Each output schema lives under outputs; its definitions are in $defs. No command reads input.",
        "input": {},
        "$defs": {
            "workspace": { "type": "object", "required": ["name", "dir", "exists", "folder"], "additionalProperties": false,
                "properties": {
                    "name": { "type": "string", "description": "The workspace name." },
                    "dir": { "type": "string", "description": "The real path of the main directory." },
                    "exists": { "type": "boolean", "description": "Whether the main directory still exists." },
                    "folder": { "type": "string", "description": "The workspace folder, which holds the data directory of each product." },
                } },
            "error": { "type": "object", "required": ["error"], "additionalProperties": false,
                "properties": { "error": { "type": "object", "required": ["code", "message"], "additionalProperties": false,
                    "properties": {
                        "code": { "enum": CODES, "description": "Stable. Scripts match this, never the message." },
                        "message": { "type": "string", "description": "For people; its wording may change." },
                    } } } },
        },
        "outputs": {
            "init": { "$ref": "#/$defs/workspace" },
            "list": { "type": "object", "required": ["workspaces"], "additionalProperties": false,
                "properties": { "workspaces": { "type": "array", "items": { "$ref": "#/$defs/workspace" } } } },
            "show": { "$ref": "#/$defs/workspace" },
            "move": { "$ref": "#/$defs/workspace" },
            "rename": { "type": "object", "required": ["old", "workspace"], "additionalProperties": false,
                "properties": { "old": { "type": "string" }, "workspace": { "$ref": "#/$defs/workspace" } } },
            "delete": { "$ref": "#/$defs/workspace" },
            "error": { "$ref": "#/$defs/error" },
        },
    })
}
