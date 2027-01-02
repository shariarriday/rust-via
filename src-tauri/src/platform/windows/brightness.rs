//! How bright a display is: that of a laptop through WMI, and a monitor over its cable, with
//! DDC/CI.

use std::{mem, ptr};

use anyhow::{Context, Result, ensure};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoIncrementMTAUsage, CoSetProxyBlanket, EOAC_NONE,
    RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_CONNECT_USE_MAX_WAIT,
    WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE, WbemLocator,
};
use windows::core::{BSTR, PCWSTR, w};
use windows_sys::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR, SetMonitorBrightness,
};
use windows_sys::Win32::Graphics::Gdi::{
    DISPLAY_DEVICEW, EnumDisplayDevicesW, GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTOPRIMARY,
    MONITORINFO, MONITORINFOEXW, MonitorFromWindow,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EDD_GET_DEVICE_INTERFACE_NAME, GetForegroundWindow,
};

use super::screens;
use crate::platform::brightness::{Panel, is_monitor, percent_of, value_of};

/// A display, for as long as it is connected.
pub type Place = HMONITOR;

/// A display whose brightness can be set.
pub struct Light {
    way: Way,
    name: Option<String>,
}

enum Way {
    BuiltIn(BuiltIn),
    Cable(Cable),
}

/// The display that the window in front is on.
pub fn display_in_front() -> Place {
    // SAFETY: plain queries. Without a window it is the primary display.
    unsafe { MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY) }
}

pub fn panel_of(&monitor: &Place) -> Result<Light> {
    let device = device(monitor).context("the display is gone")?;
    let several = screens()?.len() > 1;
    let named = |name: String| several.then_some(name);
    // Computers without a display of their own have no such thing, and say so with an error.
    if let Ok(Some(own)) = BuiltIn::find(paths(&device)) {
        return Ok(Light {
            way: Way::BuiltIn(own),
            name: named("Built-in display".into()),
        });
    }
    let cable = Cable::open(monitor)?;
    let name = match text(&cable.description()) {
        // It says no more than that it is a monitor.
        generic if generic.contains("PnP") => text(&device).trim_start_matches(r"\\.\").to_owned(),
        name => name,
    };
    Ok(Light {
        way: Way::Cable(cable),
        name: named(name),
    })
}

impl Panel for Light {
    fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    fn read(&self) -> Result<u8> {
        match &self.way {
            Way::BuiltIn(own) => own.read(),
            Way::Cable(cable) => Ok(cable.percent),
        }
    }

    fn set(&self, percent: u8) -> Result<()> {
        match &self.way {
            Way::BuiltIn(own) => own.set(percent),
            Way::Cable(cable) => cable.set(percent),
        }
    }
}

fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|&unit| unit == 0);
    String::from_utf16_lossy(&wide[..end.unwrap_or(wide.len())])
}

/// What Windows calls a display, such as `\\.\DISPLAY1`.
fn device(monitor: HMONITOR) -> Option<[u16; 32]> {
    // SAFETY: the structure knows its size, and a monitor that is gone only makes this fail.
    unsafe {
        let mut info: MONITORINFOEXW = mem::zeroed();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let told = GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()) != 0;
        told.then_some(info.szDevice)
    }
}

/// The paths of the monitors that belong to a display.
fn paths(device: &[u16; 32]) -> Vec<String> {
    let path = |i| {
        // SAFETY: the name ends with a zero, and the structure knows its size.
        unsafe {
            let mut found: DISPLAY_DEVICEW = mem::zeroed();
            found.cb = size_of::<DISPLAY_DEVICEW>() as u32;
            let how = EDD_GET_DEVICE_INTERFACE_NAME;
            let is_there = EnumDisplayDevicesW(device.as_ptr(), i, &mut found, how) != 0;
            is_there.then(|| text(&found.DeviceID))
        }
    };
    (0..).map_while(path).collect()
}

/// A laptop's own display.
struct BuiltIn {
    wmi: IWbemServices,
    /// It is one of these.
    paths: Vec<String>,
}

impl BuiltIn {
    fn find(paths: Vec<String>) -> Result<Option<Self>> {
        // SAFETY: plain COM calls. The apartment is never let go of, so no object made in it
        // can outlive it.
        let wmi = unsafe {
            CoIncrementMTAUsage()?;
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let (place, none) = (BSTR::from(r"ROOT\WMI"), BSTR::new());
            // Otherwise one that is broken would never answer.
            let wait = WBEM_FLAG_CONNECT_USE_MAX_WAIT.0;
            let wmi = locator.ConnectServer(&place, &none, &none, &none, wait, &none, None)?;
            // Otherwise it does not know who asks, and answers nothing.
            CoSetProxyBlanket(
                &wmi,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                PCWSTR::null(),
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;
            wmi
        };
        let own = Self { wmi, paths };
        let is_there = own.object("WmiMonitorBrightness")?.is_some();
        Ok(is_there.then_some(own))
    }

    /// What this class of WMI has about the display.
    fn object(&self, class: &str) -> Result<Option<IWbemClassObject>> {
        const PATIENCE: i32 = 2000;
        let all = format!("SELECT * FROM {class} WHERE Active = TRUE");
        let how = WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_FORWARD_ONLY.0 | WBEM_FLAG_RETURN_IMMEDIATELY.0);
        // SAFETY: plain COM calls, which fill in what they are given.
        unsafe {
            let all = self
                .wmi
                .ExecQuery(&BSTR::from("WQL"), &BSTR::from(all), how, None)?;
            loop {
                let mut next = [None];
                all.Next(PATIENCE, &mut next, &mut 0).ok()?;
                let [Some(object)] = next else {
                    return Ok(None);
                };
                let name = BSTR::try_from(&get(&object, w!("InstanceName"))?)?.to_string();
                if self.paths.iter().any(|path| is_monitor(path, &name)) {
                    return Ok(Some(object));
                }
            }
        }
    }

    fn read(&self) -> Result<u8> {
        let object = self.object("WmiMonitorBrightness")?;
        let object = object.context("the display is gone")?;
        let percent = u32::try_from(&get(&object, w!("CurrentBrightness"))?)?;
        Ok(percent.min(100) as u8)
    }

    fn set(&self, percent: u8) -> Result<()> {
        const CLASS: &str = "WmiMonitorBrightnessMethods";
        const METHOD: PCWSTR = w!("WmiSetBrightness");
        let object = self.object(CLASS)?.context("the display is gone")?;
        let path = BSTR::try_from(&get(&object, w!("__RELPATH"))?)?;
        let none = WBEM_GENERIC_FLAG_TYPE(0);
        // SAFETY: plain COM calls, which fill in what they are given. The name of the method
        // is a constant string.
        unsafe {
            let (mut class, mut takes) = (None, None);
            let name = BSTR::from(CLASS);
            self.wmi
                .GetObject(&name, none, None, Some(&mut class), None)?;
            let class: IWbemClassObject = class.context("Windows does not know how")?;
            class.GetMethod(METHOD, 0, &mut takes, ptr::null_mut())?;
            let takes: IWbemClassObject = takes.context("Windows does not know how")?;
            let given = takes.SpawnInstance(0)?;
            given.Put(w!("Timeout"), 0, &VARIANT::from(0_i32), 0)?;
            given.Put(w!("Brightness"), 0, &VARIANT::from(percent), 0)?;
            let method = BSTR::from(METHOD.to_string()?);
            self.wmi
                .ExecMethod(&path, &method, none, None, &given, None, None)?;
        }
        Ok(())
    }
}

fn get(object: &IWbemClassObject, name: PCWSTR) -> Result<VARIANT> {
    let mut value = VARIANT::default();
    // SAFETY: a plain COM call with a constant string, which fills in the value.
    unsafe { object.Get(name, 0, &mut value, None, None)? };
    Ok(value)
}

/// A monitor that is asked over its cable. With several that show the same, it is the first.
struct Cable {
    all: Vec<PHYSICAL_MONITOR>,
    /// The lowest and the highest value.
    range: [u32; 2],
    /// How bright it was when it was asked.
    percent: u8,
}

impl Cable {
    fn open(monitor: HMONITOR) -> Result<Self> {
        let mut count = 0;
        // SAFETY: the list has room for as many as Windows says there are.
        let all = unsafe {
            GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count);
            let mut all = vec![mem::zeroed::<PHYSICAL_MONITOR>(); count as usize];
            let found = GetPhysicalMonitorsFromHMONITOR(monitor, count, all.as_mut_ptr()) != 0;
            ensure!(found && count > 0, "Windows does not reach this display");
            all
        };
        let mut this = Self {
            all,
            range: [0; 2],
            percent: 0,
        };
        this.ask()?;
        Ok(this)
    }

    fn description(&self) -> [u16; 128] {
        self.all[0].szPhysicalMonitorDescription
    }

    fn ask(&mut self) -> Result<()> {
        /// Many do not hear it every time.
        const TRIES: usize = 3;
        let [mut lowest, mut now, mut highest] = [0; 3];
        let monitor = self.all[0].hPhysicalMonitor;
        // SAFETY: the monitor is open for as long as this lives.
        let mut ask =
            || unsafe { GetMonitorBrightness(monitor, &mut lowest, &mut now, &mut highest) != 0 };
        let told = (0..TRIES).any(|_| ask());
        ensure!(
            told && highest > lowest,
            "this monitor does not let its brightness be set over the cable; its own menu may \
             have a setting called DDC/CI for that"
        );
        self.range = [lowest, highest];
        self.percent = percent_of(now, self.range);
        Ok(())
    }

    fn set(&self, percent: u8) -> Result<()> {
        let value = value_of(percent, self.range);
        // SAFETY: the monitor is open for as long as this lives.
        let done = unsafe { SetMonitorBrightness(self.all[0].hPhysicalMonitor, value) != 0 };
        ensure!(done, "the monitor did not take its new brightness");
        Ok(())
    }
}

impl Drop for Cable {
    fn drop(&mut self) {
        // SAFETY: they were opened by `open`, and nobody uses them any more.
        unsafe { DestroyPhysicalMonitors(self.all.len() as u32, self.all.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "asks the display in front how bright it is; run it by hand with --ignored"]
    fn reads_how_bright_the_display_is() {
        // Many cannot tell, and then say why.
        match panel_of(&display_in_front()).and_then(|light| light.read()) {
            Ok(percent) => assert!(percent <= 100, "{percent}"),
            Err(error) => println!("{error:#}"),
        }
    }
}
