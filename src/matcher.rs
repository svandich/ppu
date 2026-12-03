use crate::action::Action;
use crate::config::{Config, Rule};
use glob::Pattern;
use regex::Regex;

/// Whether `rule`'s pattern matches the whole of `url`. Regex rules are
/// anchored at both ends, the same as globs, so `http://localhost` doesn't
/// also match `http://localhosting.com`.
fn rule_matches(rule: &Rule, url: &str) -> Result<bool, String> {
    if rule.regex {
        Regex::new(&format!("^(?:{})$", rule.pattern))
            .map(|re| re.is_match(url))
            .map_err(|e| e.to_string())
    } else {
        Pattern::new(&rule.pattern)
            .map(|p| p.matches(url))
            .map_err(|e| e.to_string())
    }
}

/// Finds the action to run for `url`: the first enabled rule (in order)
/// whose glob or regex pattern matches the whole URL/URI, or the configured
/// default action if nothing matches.
pub fn find_action(config: &Config, url: &str) -> Action {
    for rule in &config.rules {
        if !rule.enabled {
            continue;
        }
        match rule_matches(rule, url) {
            Ok(true) => {
                return Action {
                    command: rule.command.clone(),
                    args: rule.args.clone(),
                };
            }
            Ok(false) => {}
            Err(err) => {
                eprintln!(
                    "ppu: skipping rule '{}' with invalid pattern '{}': {err}",
                    rule.name, rule.pattern
                );
            }
        }
    }

    Action {
        command: config.default.command.clone(),
        args: config.default.args.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{DefaultAction, Rule};

    fn config_with(rules: Vec<Rule>) -> Config {
        Config {
            default: DefaultAction {
                name: "Default".into(),
                command: "firefox".into(),
                args: vec!["%u".into()],
            },
            rules,
        }
    }

    #[test]
    fn matches_first_enabled_rule() {
        let config = config_with(vec![
            Rule {
                name: "steam".into(),
                pattern: "steam://*".into(),
                command: "steam".into(),
                args: vec!["%u".into()],
                enabled: true,
                regex: false,
            },
            Rule {
                name: "youtube".into(),
                pattern: "*youtube.com*".into(),
                command: "chrome".into(),
                args: vec!["%u".into()],
                enabled: true,
                regex: false,
            },
        ]);

        let action = find_action(&config, "steam://run/440");
        assert_eq!(action.command, "steam");

        let action = find_action(&config, "https://www.youtube.com/watch?v=1");
        assert_eq!(action.command, "chrome");
    }

    #[test]
    fn disabled_rules_are_skipped() {
        let config = config_with(vec![Rule {
            name: "youtube".into(),
            pattern: "*youtube.com*".into(),
            command: "chrome".into(),
            args: vec!["%u".into()],
            enabled: false,
            regex: false,
        }]);

        let action = find_action(&config, "https://www.youtube.com/watch?v=1");
        assert_eq!(action.command, "firefox");
    }

    #[test]
    fn falls_back_to_default() {
        let config = config_with(vec![]);
        let action = find_action(&config, "https://example.com");
        assert_eq!(action.command, "firefox");
    }

    fn regex_rule(pattern: &str) -> Rule {
        Rule {
            name: "localhost".into(),
            pattern: pattern.into(),
            command: "chrome".into(),
            args: vec!["%u".into()],
            enabled: true,
            regex: true,
        }
    }

    #[test]
    fn regex_rules_match_the_whole_url() {
        let config = config_with(vec![regex_rule(r"http://localhost(:\d+)?([/?#].*)?")]);

        for url in ["http://localhost", "http://localhost:3000", "http://localhost:3000/a?b=1"] {
            assert_eq!(find_action(&config, url).command, "chrome", "{url}");
        }
        for url in [
            "http://localhosting.com",
            "http://localhost.evil.com/",
            "https://example.com/?next=http://localhost",
        ] {
            assert_eq!(find_action(&config, url).command, "firefox", "{url}");
        }
    }

    #[test]
    fn invalid_regex_rules_are_skipped() {
        let config = config_with(vec![regex_rule("http://localhost(")]);
        assert_eq!(find_action(&config, "http://localhost(").command, "firefox");
    }

    #[test]
    fn regex_flag_defaults_to_false_and_is_not_saved_when_false() {
        let config: Config = toml::from_str(include_str!("../config/config.toml")).unwrap();
        assert!(config.rules.iter().all(|r| !r.regex));
        assert!(!toml::to_string_pretty(&config).unwrap().contains("regex"));
    }

    #[test]
    fn bundled_config_routes_steam_to_steam_app() {
        let config: Config = toml::from_str(include_str!("../config/config.toml")).unwrap();

        for url in [
            "steam://run/440",
            "steamlink://open",
            "https://store.steampowered.com/app/440",
            "https://steamcommunity.com/id/someone",
        ] {
            assert_eq!(find_action(&config, url).command, "steam", "{url}");
        }
    }
}
