//! The Console offers Web Analytics before creating a Site. The Sites API
//! enables it in a second request, once creation returns a concrete Site ID.
use super::*;

/// Resolve the choice before sending sites_create. Only an unanswered form pauses the call.
pub(super) fn choose_analytics(
    account: &Account,
    values: &mut V,
    ctx: &Ctx,
    params: &V,
) -> Result<Option<V>, OperatorError> {
    if let Some(reply) = params["inputResponses"].get("confirm") {
        let choice = &reply["content"]["analytics"];
        let conflict = values.get("analytics").is_some_and(|value| value != choice);
        if reply["action"] != "accept" || !choice.is_boolean() || conflict {
            return Err(OperatorError::Confirmation(
                "Site creation was not confirmed. Do not retry unless the user asks.".into(),
            ));
        }
        values["analytics"] = choice.clone();
    }

    match values.get("analytics") {
        Some(V::Bool(_)) => Ok(None),
        Some(_) => Err("analytics must be true or false.".into()),
        None if supports_form(ctx) => Ok(Some(analytics_form(account, &values["name"]))),
        None => Ok(None), // Preserve the single create request on clients without forms.
    }
}

fn analytics_form(account: &Account, name: &V) -> V {
    let target = if account.environment.is_empty() {
        account.project.clone()
    } else {
        format!("{} / {}", account.project, account.environment)
    };
    let message = format!(
        "Create Site {name} in {target}?\nWeb Analytics tracks production domains only. \
         Tracked pageviews and events count toward billable usage. Previews are excluded."
    );
    let schema = json!({
        "type":"object",
        "properties":{"analytics":{"type":"boolean","title":"Enable Web Analytics","default":true}},
        "required":["analytics"]
    });
    confirmation_form(message, schema)
}

impl State {
    /// Creation already succeeded. Return the updated Site or a warning for the caller.
    pub(super) async fn enable_site_analytics(
        &self,
        account: &Account,
        requested_id: &str,
        site_id: &str,
        reason: Option<&str>,
    ) -> Result<V, String> {
        let mismatched = requested_id != "unique()" && requested_id != site_id;
        if site_id.is_empty() || site_id == "unique()" || mismatched {
            return Err(
                "Web Analytics was skipped because the new Site ID could not be verified.".into(),
            );
        }

        let update = self
            .site_operation(
                account,
                "sites_update_analytics",
                json!({"site_id":site_id, "enabled":true}),
                reason,
            )
            .await;
        match update {
            Ok(site) if site["$id"] == site_id && site["analyticsEnabled"].is_boolean() => {
                return analytics_result(site);
            }
            Err(OperatorError::Upstream(400..500, message)) => {
                return Err(format!("Web Analytics could not be enabled. {message}"));
            }
            Err(OperatorError::ZeroRecovery(message)) => return Err(message),
            _ => {}
        }

        // A timeout or incomplete response can follow a successful update. Read once.
        let check = self
            .site_operation(account, "sites_get", json!({"site_id":site_id}), None)
            .await;
        match check {
            Ok(site) if site["$id"] == site_id => analytics_result(site),
            Err(OperatorError::ZeroRecovery(message)) => Err(message),
            _ => Err(UNKNOWN.into()),
        }
    }

    // Use the same catalog policy, SDK and scoped credentials as the original call.
    async fn site_operation(
        &self,
        account: &Account,
        name: &str,
        arguments: V,
        reason: Option<&str>,
    ) -> Result<V, OperatorError> {
        let route = self.index.route(name)?;
        if route.scope != "project" || route.approval || route.mutating != reason.is_some() {
            return Err(format!("{name} needs a separate operator call.").into());
        }
        let values = prepare(route, &arguments)?;
        let request = BoundRequest::new(route, account, &values)?;
        self.send_sdk(account, route, request, reason).await
    }
}

const UNKNOWN: &str = "Web Analytics status is unknown. The Site data is from creation. Check sites_get before retrying Analytics.";

fn analytics_result(site: V) -> Result<V, String> {
    match site["analyticsEnabled"].as_bool() {
        Some(true) => Ok(site),
        Some(false) => Err("Web Analytics is still off.".into()),
        None => Err(UNKNOWN.into()),
    }
}
