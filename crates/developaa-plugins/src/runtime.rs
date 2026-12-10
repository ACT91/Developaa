use std::io::Read;

use sha2::{Digest, Sha256};
use wasmtime::component::{Component, Linker, ResourceTable, Val};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder};
use wasmtime_wasi::{WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

use crate::{
    validate_installed_package, validate_package, CapabilityRouter, InstalledPackage, PluginError,
    Result, MAX_CAPABILITY_PAYLOAD_BYTES,
};

const MAX_WASM_BYTES: usize = 16 * 1024 * 1024;
const MAX_WASM_MEMORY: usize = 32 * 1024 * 1024;
const DEFAULT_FUEL: u64 = 10_000_000;
const HOST_INTERFACE: &str = "developaa:plugin/host@1.0.0";

struct PluginState {
    plugin_id: String,
    router: CapabilityRouter,
    limits: StoreLimits,
    wasi: WasiCtx,
    table: ResourceTable,
}

impl WasiView for PluginState {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

#[derive(Clone)]
pub struct WasmPluginHost {
    engine: Engine,
    fuel_limit: u64,
}

impl WasmPluginHost {
    pub fn new() -> Result<Self> {
        Self::with_fuel_limit(DEFAULT_FUEL)
    }

    pub fn with_fuel_limit(fuel_limit: u64) -> Result<Self> {
        if fuel_limit == 0 {
            return Err(PluginError::InvalidPackage(
                "fuel limit must be non-zero".into(),
            ));
        }
        let mut config = Config::new();
        config.consume_fuel(true);
        let engine = Engine::new(&config).map_err(|error| {
            PluginError::InvalidPackage(format!("could not initialize WASM runtime: {error}"))
        })?;
        Ok(Self { engine, fuel_limit })
    }

    /// Run a component export with a capability-free WASI context. The only
    /// Developaa host import supplied is `developaa:plugin/host@1.0.0.call`,
    /// which dispatches JSON capability requests through the granted router.
    pub fn invoke(
        &self,
        package: &crate::ValidatedPackage,
        router: CapabilityRouter,
        export_name: &str,
    ) -> Result<String> {
        let verified = validate_package(&package.archive_path)?;
        if verified.manifest != package.manifest {
            return Err(PluginError::InvalidPackage(
                "package changed after validation".into(),
            ));
        }
        let mut archive = zip::ZipArchive::new(
            std::fs::File::open(&verified.archive_path)
                .map_err(|error| PluginError::InvalidPackage(error.to_string()))?,
        )
        .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        let mut wasm = Vec::new();
        archive
            .by_name(&verified.manifest.entrypoint)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?
            .take((MAX_WASM_BYTES + 1) as u64)
            .read_to_end(&mut wasm)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        if wasm.len() > MAX_WASM_BYTES {
            return Err(PluginError::InvalidPackage(
                "WASM component exceeds 16 MB".into(),
            ));
        }
        verify_wasm_hash(&verified.manifest, &wasm)?;
        self.execute(&verified.manifest.id, wasm, router, export_name)
    }

    pub fn invoke_installed(
        &self,
        package: &InstalledPackage,
        router: CapabilityRouter,
        export_name: &str,
    ) -> Result<String> {
        let verified = validate_installed_package(&package.install_path)?;
        if verified.manifest != package.manifest {
            return Err(PluginError::InvalidPackage(
                "installed plugin changed after validation".into(),
            ));
        }
        let wasm_path = verified.install_path.join(&verified.manifest.entrypoint);
        let metadata = std::fs::symlink_metadata(&wasm_path)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        if metadata.file_type().is_symlink()
            || !metadata.is_file()
            || metadata.len() as usize > MAX_WASM_BYTES
        {
            return Err(PluginError::InvalidPackage(
                "installed WASM component is invalid or exceeds 16 MB".into(),
            ));
        }
        let wasm = std::fs::read(wasm_path)
            .map_err(|error| PluginError::InvalidPackage(error.to_string()))?;
        verify_wasm_hash(&verified.manifest, &wasm)?;
        self.execute(&verified.manifest.id, wasm, router, export_name)
    }

    fn execute(
        &self,
        plugin_id: &str,
        wasm: Vec<u8>,
        router: CapabilityRouter,
        export_name: &str,
    ) -> Result<String> {
        let component = Component::new(&self.engine, wasm).map_err(|error| {
            PluginError::InvalidPackage(format!("invalid WASM component: {error}"))
        })?;
        let mut linker = Linker::<PluginState>::new(&self.engine);
        wasmtime_wasi::p2::add_to_linker_sync(&mut linker).map_err(|error| {
            PluginError::InvalidPackage(format!("could not register WASI interfaces: {error}"))
        })?;
        linker
            .root()
            .instance(HOST_INTERFACE)
            .map_err(|error| {
                PluginError::InvalidPackage(format!("could not define host interface: {error}"))
            })?
            .func_wrap("call", |store, (capability, payload): (String, String)| {
                if payload.len() > MAX_CAPABILITY_PAYLOAD_BYTES {
                    return Ok((Err("capability payload exceeds the 1 MB limit".to_string()),));
                }
                let decoded = match serde_json::from_str(&payload) {
                    Ok(value) => value,
                    Err(error) => {
                        return Ok((Err(format!("capability payload is invalid JSON: {error}")),))
                    }
                };
                let plugin_id = store.data().plugin_id.clone();
                let result = store
                    .data()
                    .router
                    .dispatch(&plugin_id, &capability, &decoded)
                    .map(|value| value.to_string())
                    .map_err(|error| error.to_string());
                Ok((result,))
            })
            .map_err(|error| {
                PluginError::InvalidPackage(format!(
                    "could not register host capability function: {error}"
                ))
            })?;

        let mut wasi_builder = WasiCtxBuilder::new();
        wasi_builder.allow_tcp(false).allow_udp(false);
        let state = PluginState {
            plugin_id: plugin_id.to_string(),
            router,
            limits: StoreLimitsBuilder::new()
                .memory_size(MAX_WASM_MEMORY)
                // Component-model adapters and linked WASI interfaces count
                // toward these limits too, so leave bounded headroom beyond
                // the guest's own module resources.
                .instances(64)
                .memories(4)
                .tables(16)
                .table_elements(10_000)
                .build(),
            wasi: wasi_builder.build(),
            table: ResourceTable::new(),
        };
        let mut store = Store::new(&self.engine, state);
        store.limiter(|state| &mut state.limits);
        store.set_fuel(self.fuel_limit).map_err(|error| {
            PluginError::InvalidPackage(format!("could not set plugin fuel: {error}"))
        })?;
        let instance = linker
            .instantiate(&mut store, &component)
            .map_err(|error| {
                PluginError::InvalidPackage(format!("plugin instantiation failed: {error}"))
            })?;
        let function = instance.get_func(&mut store, export_name).ok_or_else(|| {
            PluginError::InvalidPackage(format!("plugin export not found: {export_name}"))
        })?;
        let mut results = [Val::String(String::new())];
        function
            .call(&mut store, &[], &mut results)
            .map_err(|error| {
                PluginError::InvalidPackage(format!("plugin execution failed: {error}"))
            })?;
        match results.into_iter().next() {
            Some(Val::String(value)) if value.len() <= MAX_CAPABILITY_PAYLOAD_BYTES => {
                Ok(value.to_string())
            }
            Some(Val::String(_)) => Err(PluginError::PayloadTooLarge),
            _ => Err(PluginError::InvalidPackage(
                "plugin export must return a string".into(),
            )),
        }
    }
}

fn verify_wasm_hash(manifest: &crate::PluginManifest, wasm: &[u8]) -> Result<()> {
    let expected = manifest
        .files
        .get(&manifest.entrypoint)
        .ok_or_else(|| PluginError::InvalidManifest("entrypoint hash is missing".into()))?;
    let actual = format!("{:x}", Sha256::digest(wasm));
    if actual != *expected {
        return Err(PluginError::HashMismatch(manifest.entrypoint.clone()));
    }
    Ok(())
}
