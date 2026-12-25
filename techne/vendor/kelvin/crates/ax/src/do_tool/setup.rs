use serde_json::{Value, json};

use super::{Answer, Inner, with_why};

pub(super) fn run<S>(state: &mut S, inner: Inner<S>, args: &Value, local: bool, why: &Option<String>) -> Result<Answer, String> {
    let code = "return globalThis.__kelvinSetupBrief(params.snapshot)";
    let mut script = json!({"code":code, "snapshot":args["setup"], "preview":args["preview"] == true, "format":"json"});
    let tool = if local {
        script["save"] = json!(args["save"] == true);
        "setup"
    } else {
        "execute"
    };
    inner(state, tool, with_why(script, why)).map_err(|error| {
        let Ok(mut issue) = serde_json::from_str::<Value>(&error) else { return error };
        if let Some(cause) = issue["cause"].as_str().and_then(|text| text.strip_suffix(&format!("\n  at line: {code}"))) {
            issue["cause"] = json!(cause);
            let target = issue["target"].as_str().and_then(|text| text.rsplit_once(", script.js:"));
            issue["target"] = json!(target.map_or("kelvin.setup", |(name, _)| name));
        }
        issue.to_string()
    })
}
