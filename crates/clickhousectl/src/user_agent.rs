/// Canonical `User-Agent` for outbound HTTP requests: `clickhousectl/<version>`,
/// with ` (agent=<id>)` appended when running under a detected coding agent.
pub fn user_agent() -> String {
    user_agent_from(is_ai_agent::detect().map(|agent| agent.id.as_str()))
}

fn user_agent_from(detected: Option<&str>) -> String {
    let base = format!("clickhousectl/{}", crate::build_info::VERSION);
    match detected {
        Some(id) => format!("{base} (agent={id})"),
        None => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_invocation_is_just_name_and_version() {
        let ua = user_agent_from(None);
        assert_eq!(ua, format!("clickhousectl/{}", crate::build_info::VERSION));
        if cfg!(feature = "experimental") {
            assert!(ua.contains("experimental"), "got: {ua}");
        }
    }

    #[test]
    fn agent_invocation_appends_paren_comment() {
        assert_eq!(
            user_agent_from(Some("claude-code")),
            format!(
                "clickhousectl/{} (agent=claude-code)",
                crate::build_info::VERSION
            )
        );
    }

    #[test]
    fn live_user_agent_starts_with_canonical_prefix() {
        // Process env may contain an agent marker, so assert only the prefix invariant.
        let ua = user_agent();
        let prefix = format!("clickhousectl/{}", crate::build_info::VERSION);
        assert!(ua == prefix || ua.starts_with(&format!("{prefix} (")));
    }
}
