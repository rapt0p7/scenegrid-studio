//! Shared Draft-07 JSON Schema builder helpers for `studio-mcp` tool definitions.

use serde_json::{Map, Value, json};

use super::McpToolDefinition;

pub(super) fn tool(name: &str, description: &str, input_schema: Value) -> McpToolDefinition {
    McpToolDefinition {
        name: name.to_string(),
        description: description.to_string(),
        input_schema,
    }
}

pub(super) fn empty_object_schema() -> Value {
    json!({
        "type": "object",
        "properties": {},
        "required": [],
        "additionalProperties": false
    })
}

pub(super) fn object_schema<const N: usize>(
    properties: [(&str, Value); N],
    required: &[&str],
) -> Value {
    let mut props = Map::new();
    for (key, value) in properties {
        props.insert(key.to_string(), value);
    }
    let req: Vec<Value> = required
        .iter()
        .map(|name| Value::String((*name).to_string()))
        .collect();
    json!({
        "type": "object",
        "properties": props,
        "required": req,
        "additionalProperties": false
    })
}

pub(super) fn string_schema(description: &str) -> Value {
    json!({
        "type": "string",
        "description": description
    })
}

pub(super) fn rename_entity_schema(entity_label: &str, id_label: &str) -> Value {
    object_schema(
        [
            (
                "old_id",
                string_schema(&format!(
                    "Existing {id_label} of the {entity_label} to rename."
                )),
            ),
            (
                "new_id",
                string_schema(&format!("New non-empty {id_label} for the {entity_label}.")),
            ),
        ],
        &["old_id", "new_id"],
    )
}

pub(super) fn nullable_string_schema(description: &str) -> Value {
    json!({
        "type": ["string", "null"],
        "description": description
    })
}

pub(super) fn number_schema(description: &str) -> Value {
    json!({
        "type": "number",
        "description": description
    })
}

pub(super) fn nullable_number_schema(description: &str) -> Value {
    json!({
        "type": ["number", "null"],
        "description": description
    })
}

pub(super) fn bool_default_false(description: &str) -> Value {
    json!({
        "type": "boolean",
        "default": false,
        "description": description
    })
}

pub(super) fn non_negative_int_schema(description: &str) -> Value {
    json!({
        "type": "integer",
        "minimum": 0,
        "description": description
    })
}

pub(super) fn range_tuple_schema(description: &str) -> Value {
    json!({
        "type": "array",
        "items": { "type": "number" },
        "minItems": 2,
        "maxItems": 2,
        "description": description
    })
}

pub(super) fn nullable_range_tuple_schema(description: &str) -> Value {
    json!({
        "oneOf": [
            {
                "type": "array",
                "items": { "type": "number" },
                "minItems": 2,
                "maxItems": 2
            },
            { "type": "null" }
        ],
        "description": description
    })
}

pub(super) fn condition_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "param": { "type": "string", "description": "GameParamId to evaluate." },
            "operator": {
                "type": "string",
                "enum": ["==", "!=", ">", ">=", "<", "<="],
                "description": "Comparison operator."
            },
            "value": { "type": "number", "description": "Finite comparison threshold." },
            "hysteresis": { "type": ["number", "null"], "description": "Optional non-negative hysteresis dead-band (>= 0)." }
        },
        "required": ["param", "operator", "value"],
        "additionalProperties": false
    })
}

pub(super) fn quantize_type_schema() -> Value {
    json!({
        "oneOf": [
            {
                "type": "string",
                "enum": ["Immediate", "NextBeat", "NextBar"]
            },
            {
                "type": "object",
                "properties": {
                    "type": { "const": "NextGridDivision" },
                    "division": { "type": "string", "enum": ["1/4", "1/8", "1/16", "1/32"] }
                },
                "required": ["type", "division"],
                "additionalProperties": false
            },
            {
                "type": "object",
                "properties": {
                    "type": { "const": "ExactPulse" },
                    "pulseOffset": { "type": "integer", "minimum": 0 }
                },
                "required": ["type", "pulseOffset"],
                "additionalProperties": false
            }
        ],
        "description": "Musical quantization rule (QuantizeType)."
    })
}
