//! Creates Vox2MIDI's own MIDI port on Windows, through Windows MIDI Services.
//!
//! Windows makes ports in pairs: what the app plays into one end comes out of the other,
//! which is the one Ableton Live listens to. Both show up as ordinary MIDI ports.
//!
//! The API needs Windows 11 25H2. Until it is part of Windows, `Windows.Devices.Midi2.dll`
//! must sit next to the app; the installer puts it there.

use windows_core::imp::FactoryCache;
use windows_core::{Interface, HSTRING};

/// The end the app plays into.
pub const APP_END: &str = "Vox2MIDI App Side";
/// The end Live listens to.
const LIVE_END: &str = "Vox2MIDI";
/// Older versions have a MIDI service that only partly works, which Microsoft doesn't support.
const FIRST_BUILD: u32 = 26200;

/// Whether this version of Windows can create the port at all.
pub fn supported() -> bool {
    windows_version::OsVersion::current().build >= FIRST_BUILD
}

/// Creates the pair. It stays until Windows restarts its MIDI service, so Live keeps its
/// connection while the app restarts. Create it only when it isn't there yet. The error says
/// why it didn't work, in words for the person using the app.
pub fn create() -> Result<(), String> {
    if !supported() {
        let build = windows_version::OsVersion::current().build;
        return Err(format!("Vox2MIDI can make its own MIDI port on Windows 11 25H2 (build {FIRST_BUILD}) or newer. This is build {build}."));
    }
    let problem = |reason: String| format!("Windows didn't make the MIDI port. {reason}");
    match unsafe { api::service_available() } {
        Ok(true) => {}
        Ok(false) => return Err(problem("Its MIDI service isn't running.".into())),
        Err(error) => return Err(problem(error.to_string())),
    }
    let end = |name: &str, id: &str| unsafe {
        api::define(&name.into(), &"Vox2MIDI plays your voice as notes.".into(), &id.into())
    };
    let created = end(APP_END, "vox2midiapp").and_then(|a| {
        let b = end(LIVE_END, "vox2midilive")?;
        unsafe { api::create_pair(&a, &b) }
    });
    match created {
        Ok(None) => Ok(()),
        Ok(Some(reason)) => Err(problem(reason.to_string_lossy())),
        Err(error) => Err(problem(error.to_string())),
    }
}

/// The few calls needed from `Windows.Devices.Midi2`, preview 11, in the form that
/// `windows-bindgen` generates. Method tables must keep Microsoft's order; unused entries
/// are plain `usize` slots.
#[allow(non_snake_case, non_camel_case_types)]
mod api {
    use super::*;
    use std::ffi::c_void;
    use windows_core::{IInspectable_Vtbl, IUnknown, Result, RuntimeName, HRESULT};

    type Out = *mut *mut c_void;

    macro_rules! interface {
        ($name:ident, $table:ident, $id:literal, { $($slot:ident: $type:ty),* $(,)? }) => {
            windows_core::imp::define_interface!($name, $table, $id);
            #[repr(C)]
            pub struct $table {
                base__: IInspectable_Vtbl,
                $($slot: $type),*
            }
        };
    }
    macro_rules! class {
        ($name:ident, $path:literal) => {
            struct $name;
            impl RuntimeName for $name {
                const NAME: &'static str = $path;
            }
        };
    }

    class!(MidiApi, "Windows.Devices.Midi2.MidiApi");
    class!(Manager, "Windows.Devices.Midi2.Transports.Loopback.MidiLoopbackManager");
    class!(Definition, "Windows.Devices.Midi2.Transports.Loopback.MidiLoopbackEndpointDefinition");
    class!(Config, "Windows.Devices.Midi2.Transports.Loopback.MidiLoopbackCreationConfig");

    interface!(IApi, IApi_Vtbl, 0x8087b303_0519_c0de_31d1_ee0010000000, {
        EnsureServiceAvailable: unsafe extern "system" fn(*mut c_void, *mut bool) -> HRESULT,
    });
    interface!(IDefinitions, IDefinitions_Vtbl, 0x8087b303_0519_c0de_31d1_ff00f0209000, {
        CreateInstance: usize,
        CreateInstance2: usize,
        CreateInstance3: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void, Out) -> HRESULT,
    });
    interface!(IConfigs, IConfigs_Vtbl, 0x8087b303_0519_c0de_31d1_ff00f0202000, {
        CreateInstance: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, Out) -> HRESULT,
    });
    interface!(IManager, IManager_Vtbl, 0x8087b303_0519_c0de_31d1_ee00f0201000, {
        IsTransportAvailable: unsafe extern "system" fn(*mut c_void, *mut bool) -> HRESULT,
        TransportId: usize,
        CreateTransientLoopback: unsafe extern "system" fn(*mut c_void, *mut c_void, Out) -> HRESULT,
    });
    interface!(IResponse, IResponse_Vtbl, 0x8087b303_0519_c0de_31d1_dd00f0204000, {
        Success: unsafe extern "system" fn(*mut c_void, *mut bool) -> HRESULT,
        ErrorCode: usize,
        ErrorMessage: unsafe extern "system" fn(*mut c_void, Out) -> HRESULT,
    });

    pub unsafe fn service_available() -> Result<bool> {
        static API: FactoryCache<MidiApi, IApi> = FactoryCache::new();
        static MANAGER: FactoryCache<Manager, IManager> = FactoryCache::new();
        let mut service = false;
        API.call(|f| (f.vtable().EnsureServiceAvailable)(f.as_raw(), &mut service).ok())?;
        let mut loopback = false;
        MANAGER.call(|f| (f.vtable().IsTransportAvailable)(f.as_raw(), &mut loopback).ok())?;
        Ok(service && loopback)
    }

    pub unsafe fn define(name: &HSTRING, description: &HSTRING, id: &HSTRING) -> Result<IUnknown> {
        static DEFINITIONS: FactoryCache<Definition, IDefinitions> = FactoryCache::new();
        let raw = |text: &HSTRING| std::mem::transmute_copy::<HSTRING, *mut c_void>(text);
        let mut made = std::ptr::null_mut();
        DEFINITIONS.call(|f| {
            (f.vtable().CreateInstance3)(f.as_raw(), raw(name), raw(description), raw(id), &mut made).ok()
        })?;
        own(made)
    }

    /// Returns the service's explanation when it refuses.
    pub unsafe fn create_pair(a: &IUnknown, b: &IUnknown) -> Result<Option<HSTRING>> {
        static CONFIGS: FactoryCache<Config, IConfigs> = FactoryCache::new();
        static MANAGER: FactoryCache<Manager, IManager> = FactoryCache::new();
        let mut config = std::ptr::null_mut();
        CONFIGS.call(|f| (f.vtable().CreateInstance)(f.as_raw(), a.as_raw(), b.as_raw(), &mut config).ok())?;
        let config = own(config)?;
        let mut response = std::ptr::null_mut();
        MANAGER.call(|f| (f.vtable().CreateTransientLoopback)(f.as_raw(), config.as_raw(), &mut response).ok())?;
        let response: IResponse = own(response)?.cast()?;

        let mut success = false;
        (response.vtable().Success)(response.as_raw(), &mut success).ok()?;
        if success {
            return Ok(None);
        }
        let mut message = std::ptr::null_mut();
        (response.vtable().ErrorMessage)(response.as_raw(), &mut message).ok()?;
        Ok(Some(std::mem::transmute::<*mut c_void, HSTRING>(message)))
    }

    /// Takes over a returned object, which is released when dropped.
    unsafe fn own(raw: *mut c_void) -> Result<IUnknown> {
        if raw.is_null() {
            return Err(windows_core::Error::from_hresult(HRESULT(0x80004003u32 as i32))); // E_POINTER
        }
        Ok(IUnknown::from_raw(raw))
    }
}
