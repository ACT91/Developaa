//! CycloneDX 1.5 JSON export for lockfile-resolved dependencies.
//!
//! The export is generated from the same read-only lockfile snapshot as the
//! dependency inventory. It does not verify installations, licenses, checksums,
//! or advisories.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::lockfile::{LockedDependency, LockfileSummary};
use crate::registry::registry_ecosystem;

const MAX_PROJECT_NAME_CHARS: usize = 200;

/// Build a CycloneDX 1.5 JSON document from resolved lockfile entries.
///
/// Local packages (workspace members, path dependencies, and other entries
/// without a confirmed registry identity) are included without a package URL.
pub fn cyclonedx_sbom(
    project_name: &str,
    locked: &[LockedDependency],
    lockfiles: &[LockfileSummary],
) -> Value {
    let project_name: String = project_name.chars().take(MAX_PROJECT_NAME_CHARS).collect();
    let project_name = if project_name.trim().is_empty() {
        "Workspace".to_string()
    } else {
        project_name
    };

    let mut components: BTreeMap<String, Value> = BTreeMap::new();
    for entry in locked {
        let reference = bom_ref(entry);
        components
            .entry(reference.clone())
            .or_insert_with(|| component(entry, &reference));
    }

    let parsed_lockfiles: Vec<&str> = lockfiles
        .iter()
        .filter(|lockfile| lockfile.note.is_none())
        .map(|lockfile| lockfile.path.as_str())
        .collect();
    let unparsed_lockfiles: Vec<&str> = lockfiles
        .iter()
        .filter(|lockfile| lockfile.note.is_some())
        .map(|lockfile| lockfile.path.as_str())
        .collect();
    let truncated_lockfiles: Vec<&str> = lockfiles
        .iter()
        .filter(|lockfile| lockfile.truncated)
        .map(|lockfile| lockfile.path.as_str())
        .collect();

    let mut properties = vec![
        json!({"name": "developaa:source", "value": "lockfiles"}),
        json!({"name": "developaa:lockfiles", "value": parsed_lockfiles.join(", ")}),
        json!({
            "name": "developaa:note",
            "value": "Resolved versions from lockfiles. Packages are not verified as installed, package URLs are derived from lockfile entries rather than registry metadata, and advisories are not checked."
        }),
    ];
    if !unparsed_lockfiles.is_empty() {
        properties.push(json!({
            "name": "developaa:unparsed-lockfiles",
            "value": unparsed_lockfiles.join(", ")
        }));
    }
    if !truncated_lockfiles.is_empty() {
        properties.push(json!({
            "name": "developaa:truncated-lockfiles",
            "value": truncated_lockfiles.join(", ")
        }));
    }

    json!({
        "$schema": "http://cyclonedx.org/schema/bom-1.5.schema.json",
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "version": 1,
        "metadata": {
            "tools": {
                "components": [{
                    "type": "application",
                    "name": "Developaa",
                    "version": env!("CARGO_PKG_VERSION"),
                }]
            },
            "component": {
                "type": "application",
                "name": project_name,
            }
        },
        "properties": properties,
        "components": components.into_values().collect::<Vec<_>>(),
    })
}

fn component(entry: &LockedDependency, reference: &str) -> Value {
    let mut component = json!({
        "type": "library",
        "bom-ref": reference,
        "name": entry.name,
        "version": entry.version,
        "properties": properties(entry),
    });
    if let Some(purl) = purl(entry) {
        component["purl"] = Value::String(purl);
    }
    component
}

fn properties(entry: &LockedDependency) -> Value {
    let relationship = match (entry.direct, entry.local) {
        (true, true) => "direct-local",
        (true, false) => "direct",
        (false, true) => "local",
        (false, false) => "transitive",
    };
    let mut properties = vec![
        json!({"name": "developaa:lockfile", "value": entry.source}),
        json!({"name": "developaa:relationship", "value": relationship}),
    ];
    if let Some(scope) = entry.scope {
        properties.push(json!({
            "name": "developaa:scope",
            "value": scope.as_str(),
        }));
    }
    Value::Array(properties)
}

fn bom_ref(entry: &LockedDependency) -> String {
    if let Some(purl) = purl(entry) {
        return purl;
    }
    if entry.local {
        return format!(
            "urn:developaa:local:{}@{}",
            encode(&entry.name),
            encode(&entry.version)
        );
    }
    format!(
        "urn:developaa:lockfile:{}:{}@{}",
        encode(&entry.source),
        encode(&entry.name),
        encode(&entry.version)
    )
}

fn purl(entry: &LockedDependency) -> Option<String> {
    match registry_ecosystem(entry)? {
        "npm" => Some(npm_purl(&entry.name, &entry.version)),
        "crates.io" => Some(format!(
            "pkg:cargo/{}@{}",
            encode(&entry.name),
            encode(&entry.version)
        )),
        "PyPI" => Some(format!(
            "pkg:pypi/{}@{}",
            encode(&entry.name),
            encode(&entry.version)
        )),
        "Packagist" => composer_purl(&entry.name, &entry.version),
        _ => None,
    }
}

fn composer_purl(name: &str, version: &str) -> Option<String> {
    let (vendor, package) = name.split_once('/')?;
    if package.contains('/') {
        return None;
    }
    Some(format!(
        "pkg:composer/{}/{}@{}",
        encode(vendor),
        encode(package),
        encode(version)
    ))
}

fn npm_purl(name: &str, version: &str) -> String {
    if let Some(scoped) = name.strip_prefix('@') {
        if let Some((scope, package)) = scoped.split_once('/') {
            return format!(
                "pkg:npm/%40{}/{}@{}",
                encode(scope),
                encode(package),
                encode(version)
            );
        }
    }
    format!("pkg:npm/{}@{}", encode(name), encode(version))
}

fn encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::DependencyKind;

    fn locked(
        name: &str,
        version: &str,
        source: &str,
        direct: bool,
        local: bool,
    ) -> LockedDependency {
        LockedDependency {
            name: name.to_string(),
            version: version.to_string(),
            source: source.to_string(),
            direct,
            local,
            resolved: None,
            scope: None,
        }
    }

    #[test]
    fn builds_cyclonedx_components_with_relationships() {
        let mut react = locked("react", "18.3.1", "package-lock.json", true, false);
        react.resolved = Some("https://registry.npmjs.org/react/-/react-18.3.1.tgz".to_string());
        let mut loose = locked("loose-envify", "1.4.0", "package-lock.json", false, false);
        loose.resolved =
            Some("https://registry.npmjs.org/loose-envify/-/loose-envify-1.4.0.tgz".to_string());
        let locked = vec![
            react,
            loose,
            locked("demo", "0.1.0", "Cargo.lock", false, true),
        ];
        let lockfiles = vec![LockfileSummary {
            path: "package-lock.json".to_string(),
            ecosystem: "npm".to_string(),
            packages: 2,
            truncated: false,
            note: None,
        }];

        let sbom = cyclonedx_sbom("demo-workspace", &locked, &lockfiles);
        assert_eq!(
            sbom["$schema"],
            "http://cyclonedx.org/schema/bom-1.5.schema.json"
        );
        assert_eq!(sbom["bomFormat"], "CycloneDX");
        assert_eq!(sbom["specVersion"], "1.5");
        assert_eq!(sbom["metadata"]["component"]["name"], "demo-workspace");

        let components = sbom["components"].as_array().expect("components");
        assert_eq!(components.len(), 3);

        let react = components
            .iter()
            .find(|item| item["name"] == "react")
            .expect("react");
        assert_eq!(react["purl"], "pkg:npm/react@18.3.1");
        assert_eq!(react["bom-ref"], "pkg:npm/react@18.3.1");
        assert!(react["properties"]
            .as_array()
            .expect("properties")
            .iter()
            .any(|property| property["name"] == "developaa:relationship"
                && property["value"] == "direct"));

        let local = components
            .iter()
            .find(|item| item["name"] == "demo")
            .expect("local package");
        assert!(local.get("purl").is_none());
        assert_eq!(local["bom-ref"], "urn:developaa:local:demo@0.1.0");
        assert!(local["properties"]
            .as_array()
            .expect("properties")
            .iter()
            .any(|property| property["name"] == "developaa:relationship"
                && property["value"] == "local"));
    }

    #[test]
    fn encodes_scoped_npm_package_urls() {
        let mut node = locked("@types/node", "20.11.30", "package-lock.json", true, false);
        node.resolved =
            Some("https://registry.npmjs.org/@types/node/-/node-20.11.30.tgz".to_string());
        let sbom = cyclonedx_sbom("demo", &[node], &[]);
        let component = &sbom["components"][0];
        assert_eq!(component["purl"], "pkg:npm/%40types/node@20.11.30");
    }

    #[test]
    fn deduplicates_components_by_package_url() {
        let resolved = Some("https://registry.npmjs.org/react/-/react-18.3.1.tgz".to_string());
        let mut first = locked("react", "18.3.1", "package-lock.json", true, false);
        first.resolved = resolved.clone();
        let mut second = locked("react", "18.3.1", "package-lock.json", true, false);
        second.resolved = resolved;
        let sbom = cyclonedx_sbom("demo", &[first, second], &[]);
        assert_eq!(sbom["components"].as_array().expect("components").len(), 1);
    }

    #[test]
    fn omits_npm_package_urls_when_the_lockfile_resolution_does_not_match() {
        let mut alias = locked("my-alias", "18.3.1", "package-lock.json", true, false);
        alias.resolved = Some("https://registry.npmjs.org/react/-/react-18.3.1.tgz".to_string());
        let sbom = cyclonedx_sbom("demo", &[alias], &[]);
        let component = &sbom["components"][0];
        assert!(component.get("purl").is_none());
        assert_eq!(
            component["bom-ref"],
            "urn:developaa:lockfile:package-lock.json:my-alias@18.3.1"
        );

        let unresolved = locked("react", "18.3.1", "package-lock.json", true, false);
        let sbom = cyclonedx_sbom("demo", &[unresolved], &[]);
        assert!(sbom["components"][0].get("purl").is_none());
    }

    #[test]
    fn emits_cargo_package_urls_only_for_crates_io() {
        let mut registry = locked("serde", "1.0.210", "Cargo.lock", true, false);
        registry.resolved =
            Some("registry+https://github.com/rust-lang/crates.io-index".to_string());
        let sbom = cyclonedx_sbom("demo", &[registry], &[]);
        assert_eq!(sbom["components"][0]["purl"], "pkg:cargo/serde@1.0.210");

        let mut git = locked("custom", "1.0.0", "Cargo.lock", true, false);
        git.resolved = Some("git+https://github.com/example/custom#abc123".to_string());
        let sbom = cyclonedx_sbom("demo", &[git], &[]);
        let component = &sbom["components"][0];
        assert!(component.get("purl").is_none());
        assert_eq!(
            component["bom-ref"],
            "urn:developaa:lockfile:Cargo.lock:custom@1.0.0"
        );
    }

    #[test]
    fn emits_pypi_and_packagist_package_urls_only_when_confirmed() {
        let poetry = locked("typing-extensions", "4.12.2", "poetry.lock", true, false);
        let mut pipfile = locked("flask", "3.0.2", "Pipfile.lock", true, false);
        pipfile.resolved = Some("https://pypi.org/simple".to_string());
        let mut composer = locked("monolog/monolog", "v3.14.0", "composer.lock", true, false);
        composer.resolved = Some("https://packagist.org/downloads/".to_string());
        let mut custom = locked("custom/pkg", "1.2.3", "composer.lock", false, false);
        custom.resolved = Some("https://packages.example.com/downloads/".to_string());
        let mut local = locked("local/pkg", "dev-main", "composer.lock", false, true);
        local.resolved = Some("packages/local".to_string());
        let mut private = locked("private-pkg", "1.0.0", "poetry.lock", true, false);
        private.resolved = Some("https://internal.example/simple".to_string());

        let sbom = cyclonedx_sbom(
            "demo",
            &[poetry, pipfile, composer, custom, local, private],
            &[],
        );
        let components = sbom["components"].as_array().expect("components");
        let purl = |name: &str| {
            components
                .iter()
                .find(|item| item["name"] == name)
                .expect("component")
                .get("purl")
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        assert_eq!(
            purl("typing-extensions"),
            Some("pkg:pypi/typing-extensions@4.12.2".to_string())
        );
        assert_eq!(purl("flask"), Some("pkg:pypi/flask@3.0.2".to_string()));
        assert_eq!(
            purl("monolog/monolog"),
            Some("pkg:composer/monolog/monolog@v3.14.0".to_string())
        );
        assert_eq!(purl("custom/pkg"), None);
        assert_eq!(purl("local/pkg"), None);
        assert_eq!(purl("private-pkg"), None);
    }

    #[test]
    fn omits_npm_package_urls_for_git_resolutions() {
        let mut git = locked("left-pad", "1.3.0", "package-lock.json", true, false);
        git.resolved = Some("git+https://github.com/stevemao/left-pad.git".to_string());
        let sbom = cyclonedx_sbom("demo", &[git], &[]);
        assert!(sbom["components"][0].get("purl").is_none());
    }

    #[test]
    fn emits_npm_package_urls_for_pnpm_and_yarn_registry_entries() {
        let pnpm = locked("react", "18.3.1", "pnpm-lock.yaml", true, false);
        let mut berry = locked("vite", "5.4.0", "yarn.lock", true, false);
        berry.resolved = Some("vite@npm:5.4.0".to_string());
        let mut classic = locked("react-dom", "18.3.1", "yarn.lock", false, false);
        classic.resolved =
            Some("https://registry.yarnpkg.com/react-dom/-/react-dom-18.3.1.tgz#abc".to_string());
        let mut patched = locked("left-pad", "1.3.0", "yarn.lock", true, false);
        patched.resolved = Some("left-pad@patch:left-pad@npm%3A1.3.0#optional".to_string());

        let sbom = cyclonedx_sbom("demo", &[pnpm, berry, classic, patched], &[]);
        let components = sbom["components"].as_array().expect("components");
        let purl = |name: &str| {
            components
                .iter()
                .find(|item| item["name"] == name)
                .expect("component")
                .get("purl")
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        assert_eq!(purl("react"), Some("pkg:npm/react@18.3.1".to_string()));
        assert_eq!(purl("vite"), Some("pkg:npm/vite@5.4.0".to_string()));
        assert_eq!(
            purl("react-dom"),
            Some("pkg:npm/react-dom@18.3.1".to_string())
        );
        assert_eq!(purl("left-pad"), None);
    }

    #[test]
    fn records_scope_and_parsed_lockfiles_only() {
        let mut development = locked("vitest", "2.0.0", "package-lock.json", true, false);
        development.scope = Some(DependencyKind::Development);
        let lockfiles = vec![
            LockfileSummary {
                path: "package-lock.json".to_string(),
                ecosystem: "npm".to_string(),
                packages: 1,
                truncated: true,
                note: None,
            },
            LockfileSummary {
                path: "go.sum".to_string(),
                ecosystem: "other".to_string(),
                packages: 0,
                truncated: false,
                note: Some(
                    "go.sum records checksums rather than resolved versions; not read.".to_string(),
                ),
            },
        ];

        let sbom = cyclonedx_sbom("demo", &[development], &lockfiles);
        let component = &sbom["components"][0];
        assert!(component["properties"]
            .as_array()
            .expect("properties")
            .iter()
            .any(|property| property["name"] == "developaa:scope"
                && property["value"] == "development"));

        let properties = sbom["properties"].as_array().expect("properties");
        let property = |name: &str| {
            properties
                .iter()
                .find(|property| property["name"] == name)
                .expect("property")
        };
        assert_eq!(
            property("developaa:lockfiles")["value"],
            "package-lock.json"
        );
        assert_eq!(property("developaa:unparsed-lockfiles")["value"], "go.sum");
        assert_eq!(
            property("developaa:truncated-lockfiles")["value"],
            "package-lock.json"
        );
    }

    #[test]
    fn keeps_an_empty_bom_valid_and_names_blank_projects() {
        let sbom = cyclonedx_sbom("   ", &[], &[]);
        assert_eq!(sbom["metadata"]["component"]["name"], "Workspace");
        assert_eq!(sbom["components"].as_array().expect("components").len(), 0);
    }
}
