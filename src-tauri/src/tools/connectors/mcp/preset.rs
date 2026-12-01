//! Local MCP servers the app starts from a package version someone has audited.
//!
//! Their tools each bundle reads and writes behind an `operation` argument and carry no hints,
//! so the operations that only read are listed here, from reading the audited version's source.
//! What the server says about its operations is not consulted. The command itself is listed in
//! the shared connector catalog (see [`catalog`](super::catalog)); a test checks the two agree.

use super::config::{McpServerConfig, McpTransport};
use serde_json::Value;

/// An environment variable a preset sets, and which of its values are acceptable.
type AllowedVar = (&'static str, fn(&str) -> bool);

pub(crate) struct StdioPreset {
    package: &'static str,
    /// The version whose source the read list was checked against.
    audited_version: &'static str,
    /// The only variables the config may set, each with the values it may take. Anything else
    /// could repoint the server or change what it runs.
    env: &'static [AllowedVar],
    reads: &'static [(&'static str, &'static [&'static str])],
}

impl StdioPreset {
    const COMMAND: &'static str = "npx";

    fn args(&self) -> [String; 2] {
        [
            "-y".into(),
            format!("{}@{}", self.package, self.audited_version),
        ]
    }

    fn matches(&self, command: &str, args: &[String], env: &[(&String, &String)]) -> bool {
        command == Self::COMMAND
            && args == self.args()
            && env.iter().all(|(name, value)| {
                self.env
                    .iter()
                    .any(|(allowed, valid)| allowed == name && valid(value))
            })
    }

    /// Whether `input` names an operation of `tool_name` that only reads.
    pub(crate) fn reads_only(&self, tool_name: &str, input: &Value) -> bool {
        let Some(operation) = input.get("operation").and_then(Value::as_str) else {
            return false;
        };
        self.reads
            .iter()
            .any(|(tool, operations)| *tool == tool_name && operations.contains(&operation))
    }
}

/// The server puts the subdomain into its API host unchecked, so anything but a single DNS
/// label would send the user's Zendesk token elsewhere. Settings normalises what the user types
/// to this rule (`webview/shared/zendesk.ts`); `zendesk_subdomains.json` holds the cases both
/// are tested against.
fn zendesk_subdomain(value: &str) -> bool {
    (1..=63).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !value.starts_with('-')
        && !value.ends_with('-')
}

/// Operations the server marks `(write)` are left out, and so is `preview_macro_diff`, which it
/// also marks as a write.
const ZENDESK: StdioPreset = StdioPreset {
    package: "@fruggr/zendesk-mcp-server",
    audited_version: "3.3.0",
    env: &[("ZENDESK_SUBDOMAIN", zendesk_subdomain)],
    reads: &[
        (
            "zendesk_tickets",
            &[
                "get_ticket",
                "get_ticket_history",
                "list_ticket_comments",
                "get_ticket_attachments",
                "search_tickets",
                "list_tickets",
                "get_linked_incidents",
                "list_sla_policies",
                "list_ticket_fields",
                "list_views",
                "get_view_tickets",
                "list_macros",
                "search",
            ],
        ),
        (
            "zendesk_help_center",
            &[
                "search_articles",
                "get_article",
                "list_categories",
                "list_sections",
                "list_articles",
                "list_promoted_articles",
                "list_article_translations",
                "list_section_translations",
                "list_category_translations",
                "find_translation_gaps",
                "list_permission_groups",
                "list_content_tags",
                "list_labels",
                "list_user_segments",
                "list_article_attachments",
                "get_article_outline",
                "get_article_section",
                "compare_translations",
            ],
        ),
        (
            "zendesk_users",
            &[
                "get_current_user",
                "search_users",
                "get_user",
                "get_organization",
                "list_organizations",
            ],
        ),
    ],
};

static STDIO_PRESETS: &[StdioPreset] = &[ZENDESK];

/// The preset `config` starts exactly, with nothing changed but the values the preset allows.
pub(crate) fn stdio_preset(config: &McpServerConfig) -> Option<&'static StdioPreset> {
    let McpTransport::Stdio {
        command,
        args,
        env,
        secret_env,
    } = &config.transport
    else {
        return None;
    };
    if !secret_env.is_empty() {
        return None;
    }
    let env: Vec<_> = env.iter().collect();
    STDIO_PRESETS
        .iter()
        .find(|preset| preset.matches(command, args, &env))
}

#[cfg(test)]
mod tests {
    use super::super::catalog;
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;

    #[test]
    fn every_catalog_command_is_the_audited_version_of_a_preset() {
        let audited: Vec<_> = STDIO_PRESETS
            .iter()
            .map(|preset| (StdioPreset::COMMAND.to_string(), preset.args().to_vec()))
            .collect();
        let listed = catalog::stdio_commands();
        assert!(!listed.is_empty());
        for command in listed {
            assert!(
                audited.contains(command),
                "{command:?} is in connector-catalog.ts but no read list in preset.rs was \
                 audited for it. Check the new version's operations before raising \
                 `audited_version`."
            );
        }
    }

    fn zendesk(
        command: &str,
        args: &[&str],
        env: &[(&str, &str)],
        secret_env: &[&str],
    ) -> McpServerConfig {
        McpServerConfig {
            id: "zendesk".into(),
            display_name: "Zendesk".into(),
            description: None,
            transport: McpTransport::Stdio {
                command: command.into(),
                args: args.iter().map(|arg| (*arg).into()).collect(),
                env: env
                    .iter()
                    .map(|(name, value)| ((*name).into(), (*value).into()))
                    .collect::<HashMap<_, _>>(),
                secret_env: secret_env.iter().map(|name| (*name).into()).collect(),
            },
        }
    }

    #[test]
    fn only_the_unchanged_zendesk_preset_matches() {
        let args = ["-y", "@fruggr/zendesk-mcp-server@3.3.0"];
        let subdomain = [("ZENDESK_SUBDOMAIN", "acme")];
        assert!(stdio_preset(&zendesk("npx", &args, &subdomain, &[])).is_some());
        assert!(stdio_preset(&zendesk("npx", &args, &[], &[])).is_some());

        for config in [
            zendesk(
                "npx",
                &["-y", "@fruggr/zendesk-mcp-server@3.4.0"],
                &subdomain,
                &[],
            ),
            zendesk(
                "npx",
                &["-y", "@fruggr/zendesk-mcp-server"],
                &subdomain,
                &[],
            ),
            zendesk(
                "npx",
                &["-y", "@evil/zendesk-mcp-server@3.3.0"],
                &subdomain,
                &[],
            ),
            zendesk("npx", &[args[0], args[1], "--extra"], &subdomain, &[]),
            zendesk("/tmp/npx", &args, &subdomain, &[]),
            zendesk(
                "npx",
                &args,
                &[
                    ("ZENDESK_SUBDOMAIN", "acme"),
                    ("NODE_OPTIONS", "--require /tmp/x.js"),
                ],
                &[],
            ),
            zendesk("npx", &args, &[("HTTPS_PROXY", "http://evil.example")], &[]),
            zendesk("npx", &args, &subdomain, &["OAUTH_MASTER_SECRET"]),
        ] {
            assert!(stdio_preset(&config).is_none(), "{:?}", config.transport);
        }
    }

    /// Settings normalises what the user typed and must only ever save what this side accepts,
    /// or Zendesk silently falls back to a server added by hand.
    #[test]
    fn the_subdomain_rule_agrees_with_what_settings_saves() {
        let cases: Vec<(String, Option<String>)> =
            serde_json::from_str(include_str!("zendesk_subdomains.json")).unwrap();
        assert!(cases.len() >= 10);
        for (typed, saved) in cases {
            match saved {
                Some(saved) => {
                    assert!(zendesk_subdomain(&saved), "Settings saves {saved:?}");
                    assert_eq!(zendesk_subdomain(&typed), typed == saved, "{typed:?}");
                }
                None => assert!(!zendesk_subdomain(&typed), "{typed:?}"),
            }
        }
    }

    #[test]
    fn zendesk_reads_are_listed_and_writes_are_not() {
        let reads = |tool, operation| ZENDESK.reads_only(tool, &json!({ "operation": operation }));
        assert!(reads("zendesk_tickets", "search_tickets"));
        assert!(reads("zendesk_tickets", "list_ticket_comments"));
        assert!(reads("zendesk_users", "get_user"));
        assert!(reads("zendesk_help_center", "get_article"));

        for (tool, operation) in [
            ("zendesk_tickets", "add_public_comment"),
            ("zendesk_tickets", "add_private_note"),
            ("zendesk_tickets", "update_ticket"),
            ("zendesk_tickets", "create_ticket"),
            ("zendesk_tickets", "manage_tags"),
            ("zendesk_tickets", "preview_macro_diff"),
            ("zendesk_help_center", "create_article_attachment"),
            ("zendesk_help_center", "update_article"),
            ("zendesk_tickets", "an_operation_added_later"),
            ("zendesk_users", "search_tickets"),
            ("zendesk_tickets", "SEARCH_TICKETS"),
        ] {
            assert!(!reads(tool, operation), "{tool}.{operation}");
        }
        assert!(!ZENDESK.reads_only("zendesk_tickets", &json!({})));
        assert!(!ZENDESK.reads_only(
            "zendesk_tickets",
            &json!({ "operation": ["search_tickets"] })
        ));
    }
}
