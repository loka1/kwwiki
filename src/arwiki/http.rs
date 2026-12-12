//! Shared request/JSON plumbing for the Action API client.

use serde::Deserialize;

use super::{ApiResult, ArwikiClient, API_URL};

impl ArwikiClient {
    pub(super) async fn json<T: for<'de> Deserialize<'de>>(
        &self,
        params: &[(&str, &str)],
    ) -> ApiResult<T> {
        let response = self
            .http
            .get(API_URL)
            .query(params)
            .send()
            .await?
            .error_for_status()?
            .json::<T>()
            .await?;
        Ok(response)
    }
}
