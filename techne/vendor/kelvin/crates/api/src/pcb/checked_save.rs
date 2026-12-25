use kelvin_engine::core::{Call, Engine};

use super::info::validate_document;
use super::PcbHandler;
use crate::editor::apply_as;
use crate::kiapi::board::commands as bc;
use crate::kiapi::common::{ApiResponseStatus, ApiStatusCode};
use crate::server::{bad_request, status};

impl PcbHandler {
    pub(super) fn handle_checked_save(&self, engine: &mut Engine, connection: u64, client: &str, request: &bc::KelvinCheckedSave) -> Result<(), ApiResponseStatus> {
        validate_document(engine, request.document.as_ref())?;
        if self.commits.is_active(connection, client) {
            return Err(bad_request("nothing was written: finish this client's open commit with EndCommit before KelvinCheckedSave"));
        }
        let gate = self.save_gate.ok_or_else(|| status(ApiStatusCode::AsUnimplemented, "nothing was written: this server has no save check"))?;
        let expected = if request.expected_rules.is_empty() {
            None
        } else {
            let invalid = || bad_request("nothing was written: expected_rules needs a JSON array of {path, before, after} rule changes");
            let rows: serde_json::Value = serde_json::from_str(&request.expected_rules).map_err(|_| invalid())?;
            if rows.as_array().is_none_or(Vec::is_empty) {
                return Err(invalid());
            }
            Some(rows)
        };
        if request.refill {
            let stale: Vec<_> = engine.stale_pours().map(|id| id.to_string()).collect();
            if !stale.is_empty() {
                let call = Call { command: "zone.fill_selected".into(), args: serde_json::json!({ "zones": stale }) };
                let result = apply_as(engine, client, &[call]).map_err(|error| bad_request(format!("nothing was written: {error}")))?;
                if result.output.last().and_then(|row| row["filled"].as_array()).map(Vec::len) != Some(stale.len()) {
                    return Err(bad_request("nothing was written: zone refill incomplete. Check the zone outlines and rules before saving."));
                }
            }
        }
        gate(engine, expected).map_err(|why| bad_request(format!("nothing was written: {why}")))?;
        engine.save().map(|_| ()).map_err(|error| bad_request(error.to_string()))
    }
}
