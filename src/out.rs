use serde_json::Value;

#[derive(Clone, Copy)]
pub struct Json {
    pub enabled: bool,
}

impl Json {
    pub fn print_ok(self, summary: &str, payload: &Value) {
        if self.enabled {
            let mut obj = serde_json::Map::new();
            obj.insert("state".to_string(), Value::String("ok".to_string()));
            obj.insert("summary".to_string(), Value::String(summary.to_string()));
            if let Value::Object(map) = payload {
                for (k, v) in map {
                    obj.insert(k.clone(), v.clone());
                }
            }
            println!("{}", Value::Object(obj));
            return;
        }
        println!("  {summary}");
    }

    pub fn print_err(self, what: &str, detail: &str, fix: &str) {
        if self.enabled {
            let obj = serde_json::json!({
                "state": "error",
                "what": what,
                "detail": detail,
                "fix": fix,
            });
            println!("{obj}");
            return;
        }
        eprintln!("\n  {what}");
        if !detail.is_empty() {
            eprintln!("    {detail}");
        }
        if !fix.is_empty() {
            eprintln!("    {fix}");
        }
        eprintln!();
    }
}
