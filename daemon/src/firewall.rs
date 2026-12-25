pub fn permission(rules: impl IntoIterator<Item = String>, program: &str) -> Option<bool> {
    let program = program.to_lowercase();
    let mut allowed = None;
    for rule in rules {
        let mut action = "";
        let (mut active, mut inbound, mut ours) = (false, false, false);
        for (name, value) in rule.split('|').filter_map(|part| part.split_once('=')) {
            match name {
                "Action" => action = value,
                "Active" => active = value.eq_ignore_ascii_case("TRUE"),
                "Dir" => inbound = value.eq_ignore_ascii_case("In"),
                "App" => ours = expanded(value).to_lowercase() == program,
                _ => {}
            }
        }
        if !(active && inbound && ours) {
            continue;
        }
        if action.eq_ignore_ascii_case("Block") {
            return Some(false);
        }
        allowed = Some(true);
    }
    allowed
}

fn expanded(path: &str) -> String {
    let mut parts = path.split('%');
    let mut found = parts.next().unwrap_or_default().to_owned();
    while let (Some(name), Some(rest)) = (parts.next(), parts.next()) {
        found.push_str(&std::env::var(name).unwrap_or_default());
        found.push_str(rest);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const OURS: &str = r"C:\Users\Alex\AppData\Local\Programs\Tessera\tesserad.exe";

    fn rule(action: &str, direction: &str, active: &str, program: &str) -> String {
        format!("v2.32|Action={action}|Active={active}|Dir={direction}|Protocol=6|Profile=Private|App={program}|Name=Tessera|")
    }

    #[test]
    fn a_rule_for_our_program_tells_whether_others_may_connect() {
        let other = r"C:\Program Files\Mozilla Firefox\firefox.exe";
        let ours = r"c:\users\alex\appdata\local\programs\tessera\tesserad.exe";
        assert_eq!(permission([rule("Allow", "In", "TRUE", other), "v2.32|Action=Allow|Active=TRUE|Dir=In|LPort=22|".into()], OURS), None, "Windows has not asked yet");
        assert_eq!(permission([rule("Allow", "In", "TRUE", ours)], OURS), Some(true));
        assert_eq!(permission([rule("Allow", "In", "TRUE", ours), rule("Block", "In", "TRUE", ours)], OURS), Some(false), "a rule that blocks wins, as in Windows");
        assert_eq!(permission([rule("Block", "Out", "TRUE", ours), rule("Block", "In", "FALSE", ours)], OURS), None);
    }

    #[test]
    fn variables_in_a_rule_are_filled_in() {
        let (name, value) = std::env::vars().find(|(name, value)| !value.is_empty() && !name.contains('%')).unwrap();
        assert_eq!(expanded(&format!(r"%{name}%\tesserad.exe")), format!(r"{value}\tesserad.exe"));
        assert_eq!(expanded(r"C:\plain.exe"), r"C:\plain.exe");
    }
}
