// Port of KiCad 10.0.8 common/oauth/oauth_session.cpp.

use super::pkce::create_code_challenge;
use crate::remote_provider::utils::url_encode;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OauthSession {
    pub authorization_endpoint: String,
    pub client_id: String,
    pub redirect_uri: String,
    pub scope: String,
    pub state: String,
    pub code_verifier: String,
}

impl OauthSession {
    pub fn build_authorization_url(&self) -> String {
        let separator = if self.authorization_endpoint.contains('?') { "&" } else { "?" };
        format!(
            "{}{separator}response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&code_challenge_method=S256&code_challenge={}",
            self.authorization_endpoint,
            url_encode(&self.client_id),
            url_encode(&self.redirect_uri),
            url_encode(&self.scope),
            url_encode(&self.state),
            url_encode(&create_code_challenge(&self.code_verifier)),
        )
    }
}
