//! The JSON Schema of every `--json` output, as `poet-workspace schema` prints them. They are written here,
//! next to the printers in `output.rs`, and the tests check real output against them. Command inputs come from clap.

use serde_json::{json, Value as Json};

use crate::error::CODES;

fn commands() -> Json {
    use clap::CommandFactory;
    let mut root = crate::Cli::command();
    root.build();
    let mut commands = json!({});
    for command in root.get_subcommands().filter(|c| c.get_name() != "help") {
        let name = command.get_name();
        let args: Vec<_> = command
            .get_arguments()
            .filter(|a| !matches!(a.get_id().as_str(), "help" | "version"))
            .map(|arg| {
                let id = arg.get_id().as_str();
                let kind = if !arg.get_action().takes_values() {
                    "boolean"
                } else if matches!(id, "dir" | "expect") {
                    "path"
                } else {
                    "string"
                };
                let default = match (name, id) {
                    ("init" | "move", "dir") => json!("nearest .git ancestor or current directory"),
                    ("show", "name") => json!("nearest owning workspace"),
                    (_, _) if kind == "boolean" => json!(false),
                    _ => Json::Null,
                };
                json!({"id":id, "flag":arg.get_long().map(|key|format!("--{key}")), "type":kind,
                "required":arg.is_required_set(), "default":default, "global":arg.is_global_set(),
                "help":arg.get_help().map(ToString::to_string)})
            })
            .collect();
        let (prompt, unattended) = match name {
            "init" => (Some("Confirm proposed directory when different, then supply a name. Enter accepts defaults. EOF cancels."), Some("--name")),
            "delete" => (Some("Type the exact name unless --yes is supplied."), Some("--yes")),
            _ => (None,None),
        };
        commands[name] = json!({
            "arguments":args, "effect":command.get_about().map(ToString::to_string),
            "writes":matches!(name, "init"|"move"|"rename"|"delete"|"ensure"),
            "prompt":prompt, "required_unattended":unattended,
            "dry_run_output":if matches!(name,"move"|"delete"|"rename"){Some("preview")}else{None},
            "dry_run":command.get_arguments().any(|a| a.get_long()==Some("dry-run")),
            "output":if name=="schema" { "document" } else { name }
        });
    }
    commands
}

/// The whole document: the shared definitions, and one schema per output.
pub fn document() -> Json {
    let details = json!({"type":"object","additionalProperties":false,"properties":{
        "name":{"type":"string"},"parent":{"type":"string"},"holder":{"type":"string"},
        "directory":{"type":"string"},"path":{"type":"string"},"flag":{"type":"string"},
        "usage":{"type":"string"},"rule":{"type":"string"},"reason":{"type":"string"},
        "suggestion":{"type":"string"},"operation":{"type":"string"},
        "max_length":{"type":"integer"},"committed":{"type":"boolean"}
    }});
    let string = json!({"type":"string"});
    let optional = json!({"type":["string","null"]});
    let preview = json!({"type":"object","additionalProperties":false,"required":["name","root","folder","new_name","new_root","new_folder","operation","record","products","effect"],"properties":{
        "name":string,"root":string,"folder":string,"new_name":optional,"new_root":optional,"new_folder":optional,"operation":{"enum":["move","rename","delete"]},"record":string,"products":{"type":"array","items":string},"effect":string
    }});
    let doctor = json!({"type":"object","additionalProperties":false,"required":["count","registrations","findings"],"properties":{
        "count":{"type":"integer"},"registrations":{"type":"integer"},"findings":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["code","path","action"],"properties":{"code":string,"path":string,"action":string}}}
    }});
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "poet-workspace JSON interface",
        "description": "Every --json output of poet-workspace. Each output schema lives under outputs; its definitions are in $defs. Terminal answers are plain text. No structured stdin is accepted.",
        "interface_version": 2,
        "product_version": env!("CARGO_PKG_VERSION"),
        "commands": commands(),
        "exits": {"0":"success","1":"I/O or environment failure","2":"usage or refusal","141":"closed stdout"},
        "errors": {"stream":"stderr","schema":"error"},
        "interaction":"Prompts require terminal stdin and stderr and are disabled by --non-interactive. JSON controls output only.",
        "input": {},
        "$defs": {
            "workspace": { "type": "object", "required": ["name", "dir", "exists", "state", "folder"], "additionalProperties": false,
                "properties": {
                    "name": { "type": "string", "description": "The workspace name." },
                    "dir": { "type": "string", "description": "The real path of the main directory." },
                    "current":{"type":"boolean"},"parent":{"type":["string","null"]},"holder":{"type":["string","null"]},
                    "resolution":{"type":"object","additionalProperties":false,"required":["requested","resolved","selected","match","parent","precedence"],"properties":{
                        "requested":{"type":"string"},"resolved":{"type":"string"},"selected":{"type":"string"},"match":{"enum":["exact","ancestor"]},"parent":{"type":["string","null"]},"precedence":{"type":"string"}
                    }},
                    "exists": { "type": "boolean", "description": "True only when the directory was confirmed present." },
                    "state": { "enum": ["present", "missing", "inaccessible", "unknown"] },
                    "folder": { "type": "string", "description": "The workspace folder, which holds the data directory of each product." },
                } },
            "error": { "type": "object", "required": ["error"], "additionalProperties": false,
                "properties": { "error": { "type": "object", "required": ["code", "message", "details"], "additionalProperties": false,
                    "properties": {
                        "details": details,
                        "code": { "enum": CODES, "description": "Stable. Scripts match this, never the message." },
                        "message": { "type": "string", "description": "For people; its wording may change." },
                    } } } },
        },
        "outputs": {
            "preview":preview,"doctor":doctor,
            "init": { "$ref": "#/$defs/workspace" },
            "list": { "type": "object", "required": ["workspaces"], "additionalProperties": false,
                "properties": {
                    "count":{"type":"integer"},
                    "issues": { "type": "array", "items": { "type": "object", "required": ["name","path","message"], "additionalProperties": false, "properties": {
                        "name": {"type":"string"}, "path":{"type":"string"}, "message":{"type":"string"}
                    } } },
                    "workspaces": { "type": "array", "items": { "$ref": "#/$defs/workspace" } } } },
            "propose":{"type":"object","required":["name","dir","reason","command"],"additionalProperties":false,"properties":{
                "name":{"type":"string"},"dir":{"type":"string"},"reason":{"enum":["git","directory","registered"]},"command":{"type":["array","null"],"items":{"type":"string"}}}},
            "ensure":{"type":"object","required":["created","workspace"],"additionalProperties":false,"properties":{"created":{"type":"boolean"},"workspace":{"$ref":"#/$defs/workspace"}}},
            "show": { "$ref": "#/$defs/workspace" },
            "move": { "$ref": "#/$defs/workspace" },
            "rename": { "type": "object", "required": ["old", "workspace"], "additionalProperties": false,
                "properties": { "old": { "type": "string" }, "workspace": { "$ref": "#/$defs/workspace" } } },
            "delete": { "$ref": "#/$defs/workspace" },
            "error": { "$ref": "#/$defs/error" },
        },
    })
}
