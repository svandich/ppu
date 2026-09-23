use crate::action::Action;
use crate::config::Config;
use glob::Pattern;

/// Finds the action to run for `url`: the first enabled rule (in order)
/// whose glob pattern matches the whole URL/URI, or the configured default
/// action if nothing matches.
pub fn find_action(config: &Config, url: &str) -> Action {
    for rule in &config.rules {
        if !rule.enabled {
            continue;
        }
        match Pattern::new(&rule.pattern) {
            Ok(pattern) if pattern.matches(url) => {
                return Action {
                    command: rule.command.clone(),
                    args: rule.args.clone(),
                };
            }
            Ok(_) => {}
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
            },
            Rule {
                name: "youtube".into(),
                pattern: "*youtube.com*".into(),
                command: "chrome".into(),
                args: vec!["%u".into()],
                enabled: true,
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
