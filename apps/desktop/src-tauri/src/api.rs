use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use developaa_api::{
    redact_error, redact_url, referenced_variables, resolve_request, secret_account,
    validate_secret_input, validate_workspace_state, validate_workspace_state_size, ApiCollection,
    ApiEnvironment, ApiRequestSpec, ApiWorkspaceState, ResolvedApiRequest, SECRET_SERVICE_NAME,
};
use developaa_core::Core;
use developaa_protocol::types::WorkspaceId;
use serde::Serialize;

/// Minimal credential-store boundary used by the desktop shell. Tests provide
/// an in-memory implementation; production uses the operating system store.
pub trait SecretStore: Send + Sync {
    fn set(&self, account: &str, value: &str) -> Result<(), String>;
    fn get(&self, account: &str) -> Result<Option<String>, String>;
    fn delete(&self, account: &str) -> Result<(), String>;
}

pub struct KeyringSecretStore {
    service: String,
}

impl KeyringSecretStore {
    pub fn new() -> Self {
        Self::with_service(SECRET_SERVICE_NAME)
    }

    pub fn with_service(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn entry(&self, account: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(&self.service, account)
            .map_err(|error| format!("The operating system credential store is unavailable: {error}"))
    }
}

fn keyring_error(action: &str, error: keyring::Error) -> String {
    format!("Could not {action} the secret in the operating system credential store: {error}")
}

impl SecretStore for KeyringSecretStore {
    fn set(&self, account: &str, value: &str) -> Result<(), String> {
        self.entry(account)?
            .set_password(value)
            .map_err(|error| keyring_error("save", error))
    }

    fn get(&self, account: &str) -> Result<Option<String>, String> {
        match self.entry(account)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(keyring_error("read", error)),
        }
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        match self.entry(account)?.delete_credential() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(keyring_error("remove", error)),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiSecretStatus {
    pub environment_id: String,
    pub name: String,
    pub present: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiImportResult {
    pub state: ApiWorkspaceState,
    pub collections: usize,
    pub environments: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiExportSummary {
    pub collections: usize,
    pub environments: usize,
}

struct SecretReference {
    environment_id: String,
    name: String,
    account: String,
}

pub struct PreparedApiRequest {
    pub environment_name: Option<String>,
    pub request: ResolvedApiRequest,
    pub secret_values: Vec<String>,
}

fn collect_secret_references(
    workspace_id: &WorkspaceId,
    environments: &[ApiEnvironment],
) -> Result<Vec<SecretReference>, String> {
    let mut references = Vec::new();
    for environment in environments {
        for variable in &environment.variables {
            if !variable.secret {
                continue;
            }
            let account = secret_account(
                workspace_id.as_str(),
                &environment.id,
                &variable.name,
            )?;
            references.push(SecretReference {
                environment_id: environment.id.clone(),
                name: variable.name.clone(),
                account,
            });
        }
    }
    Ok(references)
}

pub(crate) async fn delete_accounts(
    secrets: &Arc<dyn SecretStore>,
    accounts: Vec<String>,
) -> Result<(), String> {
    if accounts.is_empty() {
        return Ok(());
    }
    let secrets = Arc::clone(secrets);
    tokio::task::spawn_blocking(move || {
        let mut first_error = None;
        for account in accounts {
            if let Err(error) = secrets.delete(&account) {
                first_error.get_or_insert(error);
            }
        }
        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    })
    .await
    .map_err(|error| format!("Credential-store task failed: {error}"))?
}

/// Save collections and environments after validating the candidate state and
/// removing credentials for secret variables that were deleted, renamed, or
/// changed to non-secret. A cleanup failure leaves the saved metadata intact.
pub async fn save_workspace(
    core: &Core,
    secrets: &Arc<dyn SecretStore>,
    workspace_id: &WorkspaceId,
    collections: Vec<ApiCollection>,
    environments: Vec<ApiEnvironment>,
) -> Result<ApiWorkspaceState, String> {
    let previous = core
        .api_state(workspace_id)
        .await
        .map_err(|error| error.to_string())?;
    let candidate = ApiWorkspaceState {
        collections: collections.clone(),
        environments: environments.clone(),
        history: previous.history.clone(),
    };
    validate_workspace_state(&candidate)?;
    validate_workspace_state_size(&candidate)?;

    let old_references = collect_secret_references(workspace_id, &previous.environments)?;
    let new_keys: BTreeSet<(String, String)> = collect_secret_references(workspace_id, &environments)?
        .into_iter()
        .map(|reference| (reference.environment_id, reference.name))
        .collect();
    let stale_accounts = old_references
        .into_iter()
        .filter(|reference| {
            !new_keys.contains(&(reference.environment_id.clone(), reference.name.clone()))
        })
        .map(|reference| reference.account)
        .collect();
    delete_accounts(secrets, stale_accounts).await?;

    core.save_api_workspace(workspace_id, collections, environments)
        .await
        .map_err(|error| error.to_string())
}

pub async fn remove_workspace_secrets(
    core: &Core,
    secrets: &Arc<dyn SecretStore>,
    workspace_id: &WorkspaceId,
) -> Result<(), String> {
    let state = core
        .api_state(workspace_id)
        .await
        .map_err(|error| error.to_string())?;
    let accounts: Vec<String> = collect_secret_references(workspace_id, &state.environments)?
        .into_iter()
        .map(|reference| reference.account)
        .collect();
    delete_accounts(secrets, accounts).await
}

pub async fn set_environment_secret(
    core: &Core,
    secrets: &Arc<dyn SecretStore>,
    workspace_id: &WorkspaceId,
    environment_id: &str,
    name: &str,
    value: &str,
) -> Result<(), String> {
    let state = core
        .api_state(workspace_id)
        .await
        .map_err(|error| error.to_string())?;
    let environment = state
        .environments
        .iter()
        .find(|environment| environment.id == environment_id)
        .ok_or_else(|| "The selected environment was not found.".to_string())?;
    validate_secret_input(environment, name, value)?;
    let account = secret_account(workspace_id.as_str(), environment_id, name)?;
    let secrets = Arc::clone(secrets);
    let value = value.to_string();
    tokio::task::spawn_blocking(move || secrets.set(&account, &value))
        .await
        .map_err(|error| format!("Credential-store task failed: {error}"))?
}

pub async fn clear_environment_secret(
    core: &Core,
    secrets: &Arc<dyn SecretStore>,
    workspace_id: &WorkspaceId,
    environment_id: &str,
    name: &str,
) -> Result<(), String> {
    let state = core
        .api_state(workspace_id)
        .await
        .map_err(|error| error.to_string())?;
    let environment = state
        .environments
        .iter()
        .find(|environment| environment.id == environment_id)
        .ok_or_else(|| "The selected environment was not found.".to_string())?;
    if !developaa_api::environment_secret_variable(environment, name) {
        return Err("That variable is not a secret in the selected environment.".to_string());
    }
    let account = secret_account(workspace_id.as_str(), environment_id, name)?;
    delete_accounts(secrets, vec![account]).await
}

pub async fn secret_statuses(
    core: &Core,
    secrets: &Arc<dyn SecretStore>,
    workspace_id: &WorkspaceId,
) -> Result<Vec<ApiSecretStatus>, String> {
    let state = core
        .api_state(workspace_id)
        .await
        .map_err(|error| error.to_string())?;
    let references = collect_secret_references(workspace_id, &state.environments)?;
    if references.is_empty() {
        return Ok(Vec::new());
    }
    let lookup: Vec<(String, String, String)> = references
        .iter()
        .map(|reference| {
            (
                reference.environment_id.clone(),
                reference.name.clone(),
                reference.account.clone(),
            )
        })
        .collect();
    let secrets = Arc::clone(secrets);
    let statuses = tokio::task::spawn_blocking(move || -> Result<Vec<ApiSecretStatus>, String> {
        let mut statuses = Vec::with_capacity(lookup.len());
        for (environment_id, name, account) in lookup {
            let present = secrets.get(&account)?.is_some();
            statuses.push(ApiSecretStatus {
                environment_id,
                name,
                present,
            });
        }
        Ok(statuses)
    })
    .await
    .map_err(|error| format!("Credential-store task failed: {error}"))??;
    Ok(statuses)
}

pub async fn prepare_request(
    workspace_id: &WorkspaceId,
    state: &ApiWorkspaceState,
    environment_id: Option<&str>,
    spec: &ApiRequestSpec,
    secrets: &Arc<dyn SecretStore>,
) -> Result<PreparedApiRequest, String> {
    let referenced = referenced_variables(spec)?;
    let environment = match environment_id {
        Some(id) => Some(
            state
                .environments
                .iter()
                .find(|environment| environment.id == id)
                .ok_or_else(|| "The selected environment was not found.".to_string())?,
        ),
        None => None,
    };
    if !referenced.is_empty() && environment.is_none() {
        return Err(
            "This request references environment variables; select an environment before sending."
                .to_string(),
        );
    }

    let mut variables = BTreeMap::new();
    let mut secret_lookup: Vec<(String, String)> = Vec::new();
    let mut secret_values = Vec::new();
    if let Some(environment) = environment {
        for name in &referenced {
            let variable = environment
                .variables
                .iter()
                .find(|variable| &variable.name == name)
                .ok_or_else(|| format!("Environment variable {name} is not defined."))?;
            if variable.secret {
                let account = secret_account(workspace_id.as_str(), &environment.id, name)?;
                secret_lookup.push((name.clone(), account));
            } else {
                let value = variable.value.as_ref().ok_or_else(|| {
                    format!("Environment variable {name} does not have a value.")
                })?;
                variables.insert(name.clone(), value.clone());
            }
        }
    }

    if !secret_lookup.is_empty() {
        let secrets = Arc::clone(secrets);
        let loaded = tokio::task::spawn_blocking(move || -> Result<Vec<(String, String)>, String> {
            let mut loaded = Vec::with_capacity(secret_lookup.len());
            for (name, account) in secret_lookup {
                let value = secrets.get(&account)?.ok_or_else(|| {
                    format!(
                        "Secret variable {name} is not set in the operating system credential store."
                    )
                })?;
                loaded.push((name, value));
            }
            Ok(loaded)
        })
        .await
        .map_err(|error| format!("Credential-store task failed: {error}"))??;
        for (name, value) in loaded {
            if value.is_empty() {
                return Err(format!("Secret variable {name} is empty."));
            }
            secret_values.push(value.clone());
            variables.insert(name, value);
        }
    }

    let request = resolve_request(spec, &variables)?;
    Ok(PreparedApiRequest {
        environment_name: environment.map(|environment| environment.name.clone()),
        request,
        secret_values,
    })
}

pub fn history_url(url: &str, secret_values: &[String]) -> String {
    redact_url(url, secret_values)
}

pub fn history_error(message: &str, secret_values: &[String]) -> String {
    redact_error(message, secret_values)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    use developaa_api::{
        ApiAuth, ApiEnvironmentVariable, ApiFolder, ApiHeader, ApiRequestSpec, SavedApiRequest,
    };
    use developaa_core::Core;
    use developaa_protocol::methods::WorkspaceRegisterParams;
    use developaa_protocol::types::WorkspaceId;

    use super::*;

    #[derive(Default)]
    struct MemorySecretStore {
        values: Mutex<BTreeMap<String, String>>,
    }

    impl SecretStore for MemorySecretStore {
        fn set(&self, account: &str, value: &str) -> Result<(), String> {
            self.values
                .lock()
                .map_err(|_| "secret store lock".to_string())?
                .insert(account.to_string(), value.to_string());
            Ok(())
        }

        fn get(&self, account: &str) -> Result<Option<String>, String> {
            Ok(self
                .values
                .lock()
                .map_err(|_| "secret store lock".to_string())?
                .get(account)
                .cloned())
        }

        fn delete(&self, account: &str) -> Result<(), String> {
            self.values
                .lock()
                .map_err(|_| "secret store lock".to_string())?
                .remove(account);
            Ok(())
        }
    }

    async fn setup() -> (tempfile::TempDir, Core, WorkspaceId) {
        let directory = tempfile::tempdir().expect("temp dir");
        let project_dir = directory.path().join("demo-app");
        std::fs::create_dir_all(&project_dir).expect("project dir");
        let core = Core::open(directory.path().join("data")).expect("core");
        let project = core
            .register_workspace(WorkspaceRegisterParams {
                workspace_id: WorkspaceId::new(),
                path: project_dir.to_string_lossy().to_string(),
                ide: None,
                language: None,
                framework: None,
            })
            .await
            .expect("register");
        let id = project.id.clone();
        (directory, core, id)
    }

    fn environment() -> ApiEnvironment {
        ApiEnvironment {
            id: "env_1".to_string(),
            name: "Development".to_string(),
            variables: vec![
                ApiEnvironmentVariable {
                    name: "USER_ID".to_string(),
                    value: Some("42".to_string()),
                    secret: false,
                },
                ApiEnvironmentVariable {
                    name: "TOKEN".to_string(),
                    value: None,
                    secret: true,
                },
            ],
        }
    }

    fn request() -> ApiRequestSpec {
        ApiRequestSpec {
            method: "GET".to_string(),
            url: "https://api.example.com/users/{{USER_ID}}?access_token={{TOKEN}}".to_string(),
            headers: vec![ApiHeader {
                name: "Accept".to_string(),
                value: "application/json".to_string(),
            }],
            body: None,
            auth: ApiAuth::Bearer {
                variable: "TOKEN".to_string(),
            },
        }
    }

    #[tokio::test]
    async fn stores_secret_values_only_in_the_credential_store_and_resolves_requests() {
        let (_directory, core, id) = setup().await;
        let store = Arc::new(MemorySecretStore::default());
        let secrets: Arc<dyn SecretStore> = store.clone();

        let saved = save_workspace(
            &core,
            &secrets,
            &id,
            vec![ApiCollection {
                id: "col_1".to_string(),
                name: "Users".to_string(),
                folders: vec![ApiFolder {
                    id: "folder_1".to_string(),
                    name: "Read".to_string(),
                    requests: vec![SavedApiRequest {
                        id: "req_1".to_string(),
                        name: "List users".to_string(),
                        request: request(),
                    }],
                }],
            }],
            vec![environment()],
        )
        .await
        .expect("save workspace");
        let serialized = serde_json::to_string(&saved).expect("serialize state");
        assert!(!serialized.contains("secret-value"));

        set_environment_secret(&core, &secrets, &id, "env_1", "TOKEN", "secret-value")
            .await
            .expect("set secret");
        assert_eq!(
            store.get(&format!("{id}:env_1:TOKEN")).expect("get").as_deref(),
            Some("secret-value")
        );
        let statuses = secret_statuses(&core, &secrets, &id).await.expect("statuses");
        assert_eq!(statuses.len(), 1);
        assert!(statuses[0].present);

        let prepared = prepare_request(&id, &saved, Some("env_1"), &request(), &secrets)
            .await
            .expect("prepare request");
        assert_eq!(
            prepared.request.url,
            "https://api.example.com/users/42?access_token=secret-value"
        );
        assert_eq!(prepared.request.headers[1].name, "Authorization");
        assert_eq!(prepared.request.headers[1].value, "Bearer secret-value");
        assert_eq!(prepared.secret_values, vec!["secret-value".to_string()]);
        let history_url = history_url(&prepared.request.url, &prepared.secret_values);
        assert!(!history_url.contains("secret-value"));
        assert!(history_url.contains("access_token=[REDACTED]"));
        let error = history_error(
            "error for https://api.example.com/users/42?access_token=secret-value",
            &prepared.secret_values,
        );
        assert!(!error.contains("secret-value"));

        let error = prepare_request(&id, &saved, None, &request(), &secrets)
            .await
            .err()
            .expect("environment required");
        assert!(error.contains("select an environment"));

        let invalid = save_workspace(
            &core,
            &secrets,
            &id,
            saved.collections.clone(),
            vec![ApiEnvironment {
                id: "env_1".to_string(),
                name: "Development".to_string(),
                variables: vec![ApiEnvironmentVariable {
                    name: "TOKEN".to_string(),
                    value: Some("leaked".to_string()),
                    secret: true,
                }],
            }],
        )
        .await
        .expect_err("stored secret value must be rejected");
        assert!(invalid.contains("must not include a stored value"));
        // A rejected save must not remove the existing credential.
        assert_eq!(
            store.get(&format!("{id}:env_1:TOKEN")).expect("get").as_deref(),
            Some("secret-value")
        );

        clear_environment_secret(&core, &secrets, &id, "env_1", "TOKEN")
            .await
            .expect("clear secret");
        let statuses = secret_statuses(&core, &secrets, &id).await.expect("statuses");
        assert!(!statuses[0].present);
        let error = prepare_request(&id, &saved, Some("env_1"), &request(), &secrets)
            .await
            .err()
            .expect("missing secret");
        assert!(error.contains("not set in the operating system credential store"));
    }

    #[tokio::test]
    async fn removes_stale_and_workspace_credentials_when_metadata_changes() {
        let (_directory, core, id) = setup().await;
        let store = Arc::new(MemorySecretStore::default());
        let secrets: Arc<dyn SecretStore> = store.clone();
        let environments = vec![environment()];
        save_workspace(&core, &secrets, &id, vec![], environments.clone())
            .await
            .expect("save workspace");
        set_environment_secret(&core, &secrets, &id, "env_1", "TOKEN", "secret-value")
            .await
            .expect("set secret");

        // Renaming the environment or removing the secret variable must delete
        // the old credential.
        let mut changed = environments.clone();
        changed[0].variables.remove(1);
        save_workspace(&core, &secrets, &id, vec![], changed)
            .await
            .expect("save changed workspace");
        assert_eq!(
            store.get(&format!("{id}:env_1:TOKEN")).expect("get"),
            None
        );

        save_workspace(&core, &secrets, &id, vec![], environments)
            .await
            .expect("restore environment");
        set_environment_secret(&core, &secrets, &id, "env_1", "TOKEN", "secret-value")
            .await
            .expect("set secret again");
        remove_workspace_secrets(&core, &secrets, &id)
            .await
            .expect("remove workspace secrets");
        assert_eq!(
            store.get(&format!("{id}:env_1:TOKEN")).expect("get"),
            None
        );
        let error = set_environment_secret(&core, &secrets, &id, "env_1", "USER_ID", "value")
            .await
            .expect_err("non-secret variable cannot store a credential");
        assert!(error.contains("not a secret variable"));
    }
}
