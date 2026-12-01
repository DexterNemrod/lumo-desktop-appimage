//! The MCP servers the app offers in its catalog.
//!
//! A catalog server is an established service the app vouches for, so its read-only hints are
//! believed. A server the user added by hand can label any tool read-only, and can put
//! instructions for the model in its descriptions.

use super::config::{McpServerConfig, McpTransport};
use super::preset;
use std::sync::LazyLock;

/// Read from the catalog the settings page and the web app are built from, so the two can't
/// drift apart.
const CATALOG: &str = include_str!("../../../../../webview/shared/connector-catalog.ts");

static CATALOG_URLS: LazyLock<Vec<String>> = LazyLock::new(|| {
    CATALOG
        .lines()
        .filter_map(|line| line.trim().strip_prefix("url: '"))
        .filter_map(|rest| rest.split('\'').next())
        .map(normalize)
        .collect()
});

/// `command` and `args` of the catalog's stdio servers, each written on one line with the
/// arguments right after the command.
static CATALOG_STDIO: LazyLock<Vec<(String, Vec<String>)>> = LazyLock::new(|| {
    let quoted = |text: &str| -> Vec<String> {
        text.split('\'')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect()
    };
    let mut lines = CATALOG.lines().map(str::trim);
    let mut commands = Vec::new();
    while let Some(line) = lines.next() {
        let Some(command) = line.strip_prefix("command: ") else {
            continue;
        };
        let args = lines
            .next()
            .and_then(|next| next.strip_prefix("args: ["))
            .map(quoted)
            .unwrap_or_default();
        if let Some(command) = quoted(command).pop() {
            commands.push((command, args));
        }
    }
    commands
});

fn normalize(url: &str) -> String {
    url.trim_end_matches('/').to_ascii_lowercase()
}

#[cfg(test)]
pub(super) fn stdio_commands() -> &'static [(String, Vec<String>)] {
    &CATALOG_STDIO
}

/// Whether `config` is a catalog entry: an HTTP server at exactly a catalog URL, or a stdio
/// server started exactly as the catalog lists it and as an audited preset allows. Anything
/// else counts as added by hand.
pub(crate) fn is_catalog_server(config: &McpServerConfig) -> bool {
    match &config.transport {
        McpTransport::Http { url, .. } => CATALOG_URLS.contains(&normalize(url)),
        McpTransport::Stdio { command, args, .. } => {
            CATALOG_STDIO.iter().any(|(c, a)| c == command && a == args)
                && preset::stdio_preset(config).is_some()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_is_read_from_the_shared_list() {
        assert!(CATALOG_URLS.len() >= 20, "{:?}", *CATALOG_URLS);
        assert!(CATALOG_URLS.contains(&"https://mcp.slack.com/mcp".to_string()));
        assert!(CATALOG_URLS.iter().all(|url| url.starts_with("http")));
        assert!(CATALOG_STDIO.contains(&(
            "npx".into(),
            vec!["-y".into(), "@fruggr/zendesk-mcp-server@3.3.0".into()]
        )));
        assert!(CATALOG_STDIO.iter().all(|(_, args)| !args.is_empty()));
    }
}
