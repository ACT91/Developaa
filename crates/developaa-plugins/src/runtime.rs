use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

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
const DEFAULT_WALL_CLOCK_TIMEOUT: Duration = Duration::from_secs(5);
const EPOCH_TICK_INTERVAL: Duration = Duration::from_millis(50);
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

struct EpochTicker {
    active: Arc<(Mutex<usize>, Condvar)>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

struct EpochActivity {
    active: Arc<(Mutex<usize>, Condvar)>,
}

impl EpochTicker {
    fn start(engine: Engine) -> Result<Self> {
        let active = Arc::new((Mutex::new(0usize), Condvar::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread_active = Arc::clone(&active);
        let thread_stop = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("developaa-plugin-epoch".into())
            .spawn(move || {
                let (lock, cvar) = &*thread_active;
                let mut active_calls = lock.lock().unwrap();
                loop {
                    while *active_calls == 0 && !thread_stop.load(Ordering::SeqCst) {
                        active_calls = cvar.wait(active_calls).unwrap();
                    }
                    if thread_stop.load(Ordering::SeqCst) {
                        break;
                    }
                    let (next, _) = cvar
                        .wait_timeout(active_calls, EPOCH_TICK_INTERVAL)
                        .unwrap();
                    active_calls = next;
                    if thread_stop.load(Ordering::SeqCst) {
                        break;
                    }
                    if *active_calls > 0 {
                        engine.increment_epoch();
                    }
                }
            })
            .map_err(|error| {
                PluginError::InvalidPackage(format!(
                    "could not start plugin wall-clock timer: {error}"
                ))
            })?;
        Ok(Self {
            active,
            stop,
            thread: Some(thread),
        })
    }

    fn begin(&self) -> EpochActivity {
        let (lock, cvar) = &*self.active;
        *lock.lock().unwrap() += 1;
        cvar.notify_one();
        EpochActivity {
            active: Arc::clone(&self.active),
        }
    }
}

impl Drop for EpochTicker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let (_, cvar) = &*self.active;
        cvar.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for EpochActivity {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.active;
        let mut active_calls = lock.lock().unwrap();
        *active_calls = active_calls.saturating_sub(1);
        if *active_calls == 0 {
            cvar.notify_all();
        }
    }
}

#[derive(Clone)]
pub struct WasmPluginHost {
    engine: Engine,
    fuel_limit: u64,
    wall_clock_timeout: Duration,
    ticker: Arc<EpochTicker>,
}

impl WasmPluginHost {
    pub fn new() -> Result<Self> {
        Self::with_fuel_limit(DEFAULT_FUEL)
    }

    pub fn with_fuel_limit(fuel_limit: u64) -> Result<Self> {
        Self::with_limits(fuel_limit, DEFAULT_WALL_CLOCK_TIMEOUT)
    }

    pub fn with_limits(fuel_limit: u64, wall_clock_timeout: Duration) -> Result<Self> {
        if fuel_limit == 0 {
            return Err(PluginError::InvalidPackage(
                "fuel limit must be non-zero".into(),
            ));
        }
        if wall_clock_timeout.is_zero() {
            return Err(PluginError::InvalidPackage(
                "wall-clock timeout must be non-zero".into(),
            ));
        }
        let mut config = Config::new();
        config.consume_fuel(true);
        config.epoch_interruption(true);
        let engine = Engine::new(&config).map_err(|error| {
            PluginError::InvalidPackage(format!("could not initialize WASM runtime: {error}"))
        })?;
        let ticker = Arc::new(EpochTicker::start(engine.clone())?);
        Ok(Self {
            engine,
            fuel_limit,
            wall_clock_timeout,
            ticker,
        })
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
            PluginError::InvalidPackage(format!("invalid WASM component: {error:#}"))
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
        let ticks = self
            .wall_clock_timeout
            .as_nanos()
            .div_ceil(EPOCH_TICK_INTERVAL.as_nanos());
        store.set_epoch_deadline(u64::try_from(ticks).unwrap_or(u64::MAX).max(1));
        let _epoch_activity = self.ticker.begin();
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
                PluginError::InvalidPackage(format!("plugin execution failed: {error:#}"))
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

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::Path;

    use sha2::{Digest, Sha256};

    use super::*;

    fn package_with_component(directory: &Path, component: &[u8]) -> crate::ValidatedPackage {
        let package = directory.join("component.dap");
        let hash = format!("{:x}", Sha256::digest(component));
        let manifest = serde_json::json!({
            "manifestVersion": "1",
            "id": "example.runtime-test",
            "name": "Runtime test",
            "version": "1.0.0",
            "publisher": "Developaa",
            "apiVersion": "1",
            "runtime": "wasm32-wasip2",
            "entrypoint": "plugin.wasm",
            "capabilities": [],
            "files": { "plugin.wasm": hash }
        });
        let file = std::fs::File::create(&package).unwrap();
        let mut archive = zip::ZipWriter::new(file);
        archive
            .start_file("plugin.wasm", zip::write::SimpleFileOptions::default())
            .unwrap();
        archive.write_all(component).unwrap();
        archive
            .start_file("manifest.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        archive
            .write_all(&serde_json::to_vec(&manifest).unwrap())
            .unwrap();
        archive.finish().unwrap();
        crate::validate_package(package).unwrap()
    }

    fn component(source: &str) -> Vec<u8> {
        wat::parse_str(source).unwrap()
    }

    #[test]
    fn looping_component_exhausts_its_fuel_budget() {
        let directory = tempfile::tempdir().unwrap();
        let wasm = component(
            r#"(component
                (core module $m
                    (memory (export "memory") 1)
                    (func (export "run") (result i32)
                        (loop $spin
                            br $spin)
                        unreachable))
                (core instance $i (instantiate $m))
                (func (export "run") (result string)
                    (canon lift (core func $i "run")
                        (memory (core memory $i "memory"))
                        string-encoding=utf8)))"#,
        );
        let package = package_with_component(directory.path(), &wasm);
        let error = WasmPluginHost::with_fuel_limit(10_000)
            .unwrap()
            .invoke(&package, CapabilityRouter::new(), "run")
            .unwrap_err();
        assert!(
            error.to_string().contains("fuel"),
            "unexpected runtime error: {error:?}"
        );
    }

    #[test]
    fn a_runaway_plugin_is_stopped_by_the_wall_clock_timeout() {
        let directory = tempfile::tempdir().unwrap();
        let wasm = component(
            r#"(component
                (core module $m
                    (memory (export "memory") 1)
                    (func (export "run") (result i32)
                        (loop $spin
                            br $spin)
                        unreachable))
                (core instance $i (instantiate $m))
                (func (export "run") (result string)
                    (canon lift (core func $i "run")
                        (memory (core memory $i "memory"))
                        string-encoding=utf8)))"#,
        );
        let package = package_with_component(directory.path(), &wasm);
        let started = std::time::Instant::now();
        let error = WasmPluginHost::with_limits(1_000_000_000, Duration::from_millis(100))
            .unwrap()
            .invoke(&package, CapabilityRouter::new(), "run")
            .unwrap_err();
        let message = error.to_string();
        assert!(
            message.contains("epoch") || message.contains("interrupt"),
            "unexpected runtime error: {error:?}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "wall-clock timeout did not stop the plugin promptly"
        );
    }

    #[test]
    fn zero_resource_limits_are_rejected() {
        assert!(WasmPluginHost::with_fuel_limit(0).is_err());
        assert!(WasmPluginHost::with_limits(1, Duration::ZERO).is_err());
    }

    #[test]
    fn component_cannot_reserve_memory_beyond_the_host_limit() {
        let directory = tempfile::tempdir().unwrap();
        let wasm = component(
            r#"(component
                (core module $m
                    (memory (export "memory") 513)
                    (func (export "run") (result i32)
                        (i32.const 0)))
                (core instance $i (instantiate $m))
                (func (export "run") (result string)
                    (canon lift (core func $i "run")
                        (memory (core memory $i "memory"))
                        string-encoding=utf8)))"#,
        );
        let package = package_with_component(directory.path(), &wasm);
        let error = WasmPluginHost::new()
            .unwrap()
            .invoke(&package, CapabilityRouter::new(), "run")
            .unwrap_err();
        assert!(
            error.to_string().contains("memory"),
            "unexpected runtime error: {error:?}"
        );
    }

    fn host_call_component(capability: &str, payload: &str) -> Vec<u8> {
        host_calls_component(capability, payload, 1)
    }

    fn host_calls_component(capability: &str, payload: &str, calls: usize) -> Vec<u8> {
        let source = format!(
            r#"(component
                (type $host-type (instance
                    (export "call" (func (param "capability" string) (param "payload-json" string)
                        (result (result string (error string)))))))
                (import "developaa:plugin/host@1.0.0" (instance $host (type $host-type)))
                (alias export $host "call" (func $host-call))
                (core module $main
                    (import "developaa:plugin/host@1.0.0" "call"
                        (func $call (param i32 i32 i32 i32 i32)))
                    (memory (export "memory") 1)
                    (global $bump (mut i32) (i32.const 4096))
                    (func (export "cabi_realloc") (param i32 i32 i32 i32) (result i32)
                        (local $result i32)
                        global.get $bump
                        local.tee $result
                        local.get 3
                        i32.add
                        global.set $bump
                        local.get $result)
                    (data (i32.const 32) "{capability}")
                    (data (i32.const 96) "{payload}")
                    (data (i32.const 128) "called")
                    (data (i32.const 144) "failed")
                    (func (export "run") (result i32)
                        (local $attempts i32)
                        (local $failed i32)
                        (loop $again
                            i32.const 32
                            i32.const {capability_len}
                            i32.const 96
                            i32.const {payload_len}
                            i32.const 512
                            call $call
                            i32.const 512
                            i32.load8_u
                            if
                                i32.const 1
                                local.set $failed
                            end
                            local.get $attempts
                            i32.const 1
                            i32.add
                            local.set $attempts
                            local.get $attempts
                            i32.const {calls}
                            i32.lt_u
                            br_if $again)
                        i32.const 0
                        local.get $failed
                        if (result i32)
                            i32.const 144
                        else
                            i32.const 128
                        end
                        i32.store
                        i32.const 4
                        i32.const 6
                        i32.store
                        i32.const 0))
                (core module $shim
                    (type $call-type (func (param i32 i32 i32 i32 i32)))
                    (table (export "$imports") 1 1 funcref)
                    (func (export "call") (type $call-type)
                        local.get 0
                        local.get 1
                        local.get 2
                        local.get 3
                        local.get 4
                        i32.const 0
                        call_indirect (type $call-type)))
                (core instance $shim-instance (instantiate $shim))
                (alias core export $shim-instance "call" (core func $shim-call))
                (core instance $host-instance (export "call" (func $shim-call)))
                (core instance $main-instance (instantiate $main
                    (with "developaa:plugin/host@1.0.0" (instance $host-instance))))
                (alias core export $main-instance "memory" (core memory $memory))
                (alias core export $main-instance "cabi_realloc" (core func $realloc))
                (alias core export $main-instance "run" (core func $run))
                (core func $lowered-call (canon lower (func $host-call)
                    (memory $memory) (realloc $realloc) string-encoding=utf8))
                (core instance $actual (export "0" (func $lowered-call)))
                (core module $fixup
                    (type $call-type (func (param i32 i32 i32 i32 i32)))
                    (import "actual" "0" (func $actual (type $call-type)))
                    (import "shim" "$imports" (table 1 1 funcref))
                    (elem (i32.const 0) $actual))
                (core instance $fixup-instance (instantiate $fixup
                    (with "actual" (instance $actual))
                    (with "shim" (instance $shim-instance))))
                (func (export "run") (result string)
                    (canon lift (core func $run) (memory $memory) string-encoding=utf8)))"#,
            capability_len = capability.len(),
            payload_len = payload.len(),
            calls = calls,
        );
        component(&source)
    }

    #[test]
    fn a_guest_call_without_a_grant_is_denied_and_audited() {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("store");
        let wasm = host_call_component("diagnostics.read", "{}");
        let package = package_with_component(directory.path(), &wasm);
        let mut router = CapabilityRouter::new();
        router.enable_audit(&store, "example.runtime-test", "1.0.0", "Developaa");

        let output = WasmPluginHost::new()
            .unwrap()
            .invoke(&package, router, "run")
            .unwrap();
        assert_eq!(output, "failed");

        let events = crate::read_audit_log(&store, 10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].action, "capability");
        assert_eq!(events[0].outcome, "denied");
        assert!(events[0]
            .detail
            .as_deref()
            .unwrap()
            .contains("diagnostics.read"));
    }

    #[test]
    fn a_guest_call_to_a_slow_handler_is_timed_out_and_audited() {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("store");
        let wasm = host_call_component("diagnostics.read", "{}");
        let package = package_with_component(directory.path(), &wasm);
        let mut router = CapabilityRouter::with_handler_timeout(Duration::from_millis(40)).unwrap();
        router
            .grant("example.runtime-test", "diagnostics.read")
            .unwrap();
        router
            .register_handler("diagnostics.read", |_| {
                std::thread::sleep(Duration::from_millis(500));
                Ok(serde_json::json!([]))
            })
            .unwrap();
        router.enable_audit(&store, "example.runtime-test", "1.0.0", "Developaa");

        let output = WasmPluginHost::new()
            .unwrap()
            .invoke(&package, router, "run")
            .unwrap();
        assert_eq!(output, "failed");

        let events = crate::read_audit_log(&store, 10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].action, "capability");
        assert_eq!(events[0].outcome, "failed");
        let detail = events[0].detail.as_deref().unwrap();
        assert!(detail.contains("diagnostics.read"));
        assert!(detail.contains("timed out"));
    }

    #[test]
    fn a_guest_call_to_a_failing_handler_is_reported_and_audited() {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("store");
        let wasm = host_call_component("diagnostics.read", "{}");
        let package = package_with_component(directory.path(), &wasm);
        let mut router = CapabilityRouter::new();
        router
            .grant("example.runtime-test", "diagnostics.read")
            .unwrap();
        router
            .register_handler("diagnostics.read", |_| {
                Err(PluginError::InvalidPackage(
                    "diagnostics unavailable".into(),
                ))
            })
            .unwrap();
        router.enable_audit(&store, "example.runtime-test", "1.0.0", "Developaa");

        let output = WasmPluginHost::new()
            .unwrap()
            .invoke(&package, router, "run")
            .unwrap();
        assert_eq!(output, "failed");

        let events = crate::read_audit_log(&store, 10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].outcome, "failed");
        assert!(events[0]
            .detail
            .as_deref()
            .unwrap()
            .contains("diagnostics unavailable"));
    }

    #[test]
    fn a_granted_guest_call_reaches_its_handler() {
        let directory = tempfile::tempdir().unwrap();
        let wasm = host_call_component("diagnostics.read", "{}");
        let package = package_with_component(directory.path(), &wasm);
        let mut router = CapabilityRouter::new();
        router
            .grant("example.runtime-test", "diagnostics.read")
            .unwrap();
        router
            .register_handler("diagnostics.read", |_| Ok(serde_json::json!([])))
            .unwrap();

        let output = WasmPluginHost::new()
            .unwrap()
            .invoke(&package, router, "run")
            .unwrap();
        assert_eq!(output, "called");
    }

    #[test]
    fn malformed_capability_payloads_are_rejected_without_audit_noise() {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("store");
        let wasm = host_call_component("diagnostics.read", "{");
        let package = package_with_component(directory.path(), &wasm);
        let mut router = CapabilityRouter::new();
        router
            .grant("example.runtime-test", "diagnostics.read")
            .unwrap();
        router
            .register_handler("diagnostics.read", |_| Ok(serde_json::json!([])))
            .unwrap();
        router.enable_audit(&store, "example.runtime-test", "1.0.0", "Developaa");

        let output = WasmPluginHost::new()
            .unwrap()
            .invoke(&package, router, "run")
            .unwrap();
        assert_eq!(output, "failed");
        assert!(crate::read_audit_log(&store, 10).unwrap().is_empty());
    }

    #[test]
    fn invalid_capability_payload_shapes_are_rejected_and_audited() {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("store");
        let wasm = host_call_component("diagnostics.read", "[]");
        let package = package_with_component(directory.path(), &wasm);
        let mut router = CapabilityRouter::new();
        router
            .grant("example.runtime-test", "diagnostics.read")
            .unwrap();
        router
            .register_handler("diagnostics.read", |_| Ok(serde_json::json!([])))
            .unwrap();
        router.enable_audit(&store, "example.runtime-test", "1.0.0", "Developaa");

        let output = WasmPluginHost::new()
            .unwrap()
            .invoke(&package, router, "run")
            .unwrap();
        assert_eq!(output, "failed");

        let events = crate::read_audit_log(&store, 10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].action, "capability");
        assert_eq!(events[0].outcome, "failed");
        assert!(events[0]
            .detail
            .as_deref()
            .unwrap()
            .contains("empty JSON object"));
    }

    #[test]
    fn a_looping_guest_is_stopped_by_the_host_call_limit_and_audited_once() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("store");
        let wasm = host_calls_component("diagnostics.read", "{}", 4);
        let package = package_with_component(directory.path(), &wasm);
        let handler_calls = Arc::new(AtomicUsize::new(0));
        let calls = Arc::clone(&handler_calls);
        let mut router = CapabilityRouter::with_call_limit(2).unwrap();
        router
            .grant("example.runtime-test", "diagnostics.read")
            .unwrap();
        router
            .register_handler("diagnostics.read", move |_| {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(serde_json::json!([]))
            })
            .unwrap();
        router.enable_audit(&store, "example.runtime-test", "1.0.0", "Developaa");

        let output = WasmPluginHost::new()
            .unwrap()
            .invoke(&package, router, "run")
            .unwrap();
        assert_eq!(output, "failed");
        assert_eq!(handler_calls.load(Ordering::SeqCst), 2);

        let events = crate::read_audit_log(&store, 10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].action, "capability");
        assert_eq!(events[0].outcome, "failed");
        let detail = events[0].detail.as_deref().unwrap();
        assert!(detail.contains("diagnostics.read"));
        assert!(detail.contains("call limit"));
    }

    fn wasi_filesystem_component() -> Vec<u8> {
        component(
            r#"(component
                (import "wasi:filesystem/types@0.2.12" (instance $types
                    (export "descriptor" (type (sub resource)))))
                (alias export $types "descriptor" (type $descriptor))
                (type $preopens-type (instance
                    (export "get-directories"
                        (func (result (list (tuple (own $descriptor) string)))))))
                (import "wasi:filesystem/preopens@0.2.12" (instance $preopens (type $preopens-type)))
                (alias export $preopens "get-directories" (func $host-get-directories))
                (core module $main
                    (import "wasi:filesystem/preopens@0.2.12" "get-directories"
                        (func $get-directories (param i32)))
                    (memory (export "memory") 1)
                    (global $bump (mut i32) (i32.const 4096))
                    (func (export "cabi_realloc") (param i32 i32 i32 i32) (result i32)
                        (local $result i32)
                        global.get $bump
                        local.tee $result
                        local.get 3
                        i32.add
                        global.set $bump
                        local.get $result)
                    (data (i32.const 16) "empty")
                    (data (i32.const 32) "found")
                    (func (export "run") (result i32)
                        (local $text i32)
                        i32.const 512
                        call $get-directories
                        (i32.load offset=4 (i32.const 512))
                        i32.eqz
                        if
                            i32.const 16
                            local.set $text
                        else
                            i32.const 32
                            local.set $text
                        end
                        i32.const 0
                        local.get $text
                        i32.store
                        i32.const 4
                        i32.const 5
                        i32.store
                        i32.const 0))
                (core module $shim
                    (type $call-type (func (param i32)))
                    (table (export "$imports") 1 1 funcref)
                    (func (export "call") (type $call-type)
                        local.get 0
                        i32.const 0
                        call_indirect (type $call-type)))
                (core instance $shim-instance (instantiate $shim))
                (alias core export $shim-instance "call" (core func $shim-call))
                (core instance $preopens-instance (export "get-directories" (func $shim-call)))
                (core instance $main-instance (instantiate $main
                    (with "wasi:filesystem/preopens@0.2.12" (instance $preopens-instance))))
                (alias core export $main-instance "memory" (core memory $memory))
                (alias core export $main-instance "cabi_realloc" (core func $realloc))
                (alias core export $main-instance "run" (core func $run))
                (core func $lowered-get-directories (canon lower (func $host-get-directories)
                    (memory $memory) (realloc $realloc) string-encoding=utf8))
                (core instance $actual (export "0" (func $lowered-get-directories)))
                (core module $fixup
                    (type $call-type (func (param i32)))
                    (import "actual" "0" (func $actual (type $call-type)))
                    (import "shim" "$imports" (table 1 1 funcref))
                    (elem (i32.const 0) $actual))
                (core instance $fixup-instance (instantiate $fixup
                    (with "actual" (instance $actual))
                    (with "shim" (instance $shim-instance))))
                (func (export "run") (result string)
                    (canon lift (core func $run) (memory $memory) string-encoding=utf8)))"#,
        )
    }

    #[test]
    fn a_guest_sees_no_preopened_filesystem_directories() {
        let directory = tempfile::tempdir().unwrap();
        let wasm = wasi_filesystem_component();
        let package = package_with_component(directory.path(), &wasm);
        let output = WasmPluginHost::new()
            .unwrap()
            .invoke(&package, CapabilityRouter::new(), "run")
            .unwrap();
        assert_eq!(output, "empty");
    }

    fn wasi_network_component() -> Vec<u8> {
        component(
            r#"(component
                (import "wasi:sockets/network@0.2.12" (instance $network
                    (type (;0;) (enum
                        "unknown" "access-denied" "not-supported" "invalid-argument" "out-of-memory" "timeout"
                        "concurrency-conflict" "not-in-progress" "would-block" "invalid-state" "new-socket-limit"
                        "address-not-bindable" "address-in-use" "remote-unreachable" "connection-refused"
                        "connection-reset" "connection-aborted" "datagram-too-large" "name-unresolvable"
                        "temporary-resolver-failure" "permanent-resolver-failure"))
                    (export (;1;) "error-code" (type (eq 0)))
                    (type (;2;) (enum "ipv4" "ipv6"))
                    (export (;3;) "ip-address-family" (type (eq 2)))))
                (alias export $network "error-code" (type $error-code))
                (alias export $network "ip-address-family" (type $ip-address-family))
                (import "wasi:sockets/tcp@0.2.12" (instance $tcp
                    (export "tcp-socket" (type (sub resource)))))
                (alias export $tcp "tcp-socket" (type $tcp-socket))
                (type $create-type (instance
                    (alias outer 1 $ip-address-family (type (;0;)))
                    (export (;1;) "ip-address-family" (type (eq 0)))
                    (alias outer 1 $tcp-socket (type (;2;)))
                    (export (;3;) "tcp-socket" (type (eq 2)))
                    (alias outer 1 $error-code (type (;4;)))
                    (export (;5;) "error-code" (type (eq 4)))
                    (type (;6;) (own 3))
                    (type (;7;) (result 6 (error 5)))
                    (type (;8;) (func (param "address-family" 1) (result 7)))
                    (export (;0;) "create-tcp-socket" (func (type 8)))))
                (import "wasi:sockets/tcp-create-socket@0.2.12" (instance $create (type $create-type)))
                (alias export $create "create-tcp-socket" (func $host-create-tcp-socket))
                (core module $main
                    (import "wasi:sockets/tcp-create-socket@0.2.12" "create-tcp-socket"
                        (func $create-tcp-socket (param i32 i32)))
                    (memory (export "memory") 1)
                    (global $bump (mut i32) (i32.const 4096))
                    (func (export "cabi_realloc") (param i32 i32 i32 i32) (result i32)
                        (local $result i32)
                        global.get $bump
                        local.tee $result
                        local.get 3
                        i32.add
                        global.set $bump
                        local.get $result)
                    (data (i32.const 16) "blocked")
                    (data (i32.const 32) "allowed")
                    (func (export "run") (result i32)
                        (local $text i32)
                        i32.const 0
                        i32.const 512
                        call $create-tcp-socket
                        (i32.load8_u (i32.const 512))
                        if
                            i32.const 16
                            local.set $text
                        else
                            i32.const 32
                            local.set $text
                        end
                        i32.const 0
                        local.get $text
                        i32.store
                        i32.const 4
                        i32.const 7
                        i32.store
                        i32.const 0))
                (core module $shim
                    (type $call-type (func (param i32 i32)))
                    (table (export "$imports") 1 1 funcref)
                    (func (export "call") (type $call-type)
                        local.get 0
                        local.get 1
                        i32.const 0
                        call_indirect (type $call-type)))
                (core instance $shim-instance (instantiate $shim))
                (alias core export $shim-instance "call" (core func $shim-call))
                (core instance $create-instance (export "create-tcp-socket" (func $shim-call)))
                (core instance $main-instance (instantiate $main
                    (with "wasi:sockets/tcp-create-socket@0.2.12" (instance $create-instance))))
                (alias core export $main-instance "memory" (core memory $memory))
                (alias core export $main-instance "cabi_realloc" (core func $realloc))
                (alias core export $main-instance "run" (core func $run))
                (core func $lowered-create-tcp-socket (canon lower (func $host-create-tcp-socket)
                    (memory $memory) (realloc $realloc) string-encoding=utf8))
                (core instance $actual (export "0" (func $lowered-create-tcp-socket)))
                (core module $fixup
                    (type $call-type (func (param i32 i32)))
                    (import "actual" "0" (func $actual (type $call-type)))
                    (import "shim" "$imports" (table 1 1 funcref))
                    (elem (i32.const 0) $actual))
                (core instance $fixup-instance (instantiate $fixup
                    (with "actual" (instance $actual))
                    (with "shim" (instance $shim-instance))))
                (func (export "run") (result string)
                    (canon lift (core func $run) (memory $memory) string-encoding=utf8)))"#,
        )
    }

    #[test]
    fn a_guest_cannot_create_tcp_sockets() {
        let directory = tempfile::tempdir().unwrap();
        let wasm = wasi_network_component();
        let package = package_with_component(directory.path(), &wasm);
        let output = WasmPluginHost::new()
            .unwrap()
            .invoke(&package, CapabilityRouter::new(), "run")
            .unwrap();
        assert_eq!(output, "blocked");
    }

    #[test]
    fn a_guest_cannot_grow_memory_past_the_host_limit() {
        let directory = tempfile::tempdir().unwrap();
        let wasm = component(
            r#"(component
                (core module $m
                    (memory (export "memory") 1)
                    (data (i32.const 16) "blocked")
                    (data (i32.const 32) "allowed")
                    (func (export "run") (result i32)
                        (local $text i32)
                        (if (i32.eq (memory.grow (i32.const 512)) (i32.const -1))
                            (then (local.set $text (i32.const 16)))
                            (else (local.set $text (i32.const 32))))
                        i32.const 0
                        local.get $text
                        i32.store
                        i32.const 4
                        i32.const 7
                        i32.store
                        i32.const 0))
                (core instance $i (instantiate $m))
                (func (export "run") (result string)
                    (canon lift (core func $i "run")
                        (memory (core memory $i "memory"))
                        string-encoding=utf8)))"#,
        );
        let package = package_with_component(directory.path(), &wasm);
        let output = WasmPluginHost::new()
            .unwrap()
            .invoke(&package, CapabilityRouter::new(), "run")
            .unwrap();
        assert_eq!(output, "blocked");
    }

    #[test]
    fn a_trapping_plugin_is_reported_as_an_invocation_failure() {
        let directory = tempfile::tempdir().unwrap();
        let wasm = component(
            r#"(component
                (core module $m
                    (memory (export "memory") 1)
                    (func (export "run") (result i32)
                        unreachable))
                (core instance $i (instantiate $m))
                (func (export "run") (result string)
                    (canon lift (core func $i "run")
                        (memory (core memory $i "memory"))
                        string-encoding=utf8)))"#,
        );
        let package = package_with_component(directory.path(), &wasm);
        let error = WasmPluginHost::new()
            .unwrap()
            .invoke(&package, CapabilityRouter::new(), "run")
            .unwrap_err();
        assert!(
            error.to_string().contains("unreachable"),
            "unexpected runtime error: {error:?}"
        );
    }

    #[test]
    fn an_oversized_plugin_result_is_rejected() {
        let directory = tempfile::tempdir().unwrap();
        let wasm = component(
            r#"(component
                (core module $m
                    (memory (export "memory") 17)
                    (func (export "run") (result i32)
                        i32.const 0
                        i32.const 16
                        i32.store
                        i32.const 4
                        i32.const 1048577
                        i32.store
                        i32.const 0))
                (core instance $i (instantiate $m))
                (func (export "run") (result string)
                    (canon lift (core func $i "run")
                        (memory (core memory $i "memory"))
                        string-encoding=utf8)))"#,
        );
        let package = package_with_component(directory.path(), &wasm);
        let error = WasmPluginHost::new()
            .unwrap()
            .invoke(&package, CapabilityRouter::new(), "run")
            .unwrap_err();
        assert!(
            error.to_string().contains("payload exceeds"),
            "unexpected runtime error: {error:?}"
        );
    }

    #[test]
    fn a_missing_export_is_rejected_before_execution() {
        let directory = tempfile::tempdir().unwrap();
        let wasm = component(
            r#"(component
                (core module $m
                    (memory (export "memory") 1)
                    (func (export "run") (result i32)
                        i32.const 0))
                (core instance $i (instantiate $m))
                (func (export "run") (result string)
                    (canon lift (core func $i "run")
                        (memory (core memory $i "memory"))
                        string-encoding=utf8)))"#,
        );
        let package = package_with_component(directory.path(), &wasm);
        let error = WasmPluginHost::new()
            .unwrap()
            .invoke(&package, CapabilityRouter::new(), "missing")
            .unwrap_err();
        assert!(
            error.to_string().contains("export not found"),
            "unexpected runtime error: {error:?}"
        );
    }

    #[test]
    fn a_plugin_that_does_not_match_the_export_abi_is_rejected() {
        let directory = tempfile::tempdir().unwrap();
        let wasm = component(
            r#"(component
                (core module $m
                    (memory (export "memory") 1)
                    (func (export "run")))
                (core instance $i (instantiate $m))
                (func (export "run") (result string)
                    (canon lift (core func $i "run")
                        (memory (core memory $i "memory"))
                        string-encoding=utf8)))"#,
        );
        let package = package_with_component(directory.path(), &wasm);
        let error = WasmPluginHost::new()
            .unwrap()
            .invoke(&package, CapabilityRouter::new(), "run")
            .unwrap_err();
        assert!(
            error.to_string().contains("invalid WASM component"),
            "unexpected runtime error: {error:?}"
        );
    }
}
