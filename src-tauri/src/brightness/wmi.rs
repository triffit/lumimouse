use windows::core::Result as WinResult;
use windows::core::{Error as WinError, BSTR, VARIANT, w};
use windows::Win32::System::Com::*;
use windows::Win32::System::Rpc::*;
use windows::Win32::System::Wmi::*;

use super::{Backend, BrightnessError};

pub struct WmiBackend {
    services: IWbemServices,
}

impl WmiBackend {
    pub fn new() -> Result<Self, BrightnessError> {
        unsafe { Self::init() }.map_err(|e| BrightnessError::Init(format!("{e}")))
    }

    unsafe fn init() -> WinResult<Self> {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED).ok();
        let locator: IWbemLocator =
            CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let services = locator.ConnectServer(
            &BSTR::from("ROOT\\WMI"),
            &BSTR::new(),
            &BSTR::new(),
            &BSTR::new(),
            0,
            &BSTR::new(),
            None,
        )?;
        CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        Ok(Self { services })
    }

    unsafe fn get_inner(&self) -> WinResult<u8> {
        let enumerator = self.services.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from("SELECT CurrentBrightness FROM WmiMonitorBrightness"),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )?;
        let mut row: [Option<IWbemClassObject>; 1] = [None];
        let mut got = 0u32;
        enumerator.Next(WBEM_INFINITE, &mut row, &mut got).ok()?;
        let obj = row[0]
            .as_ref()
            .ok_or_else(|| WinError::from(windows::Win32::Foundation::E_FAIL))?;
        let mut v = VARIANT::default();
        obj.Get(w!("CurrentBrightness"), 0, &mut v, None, None)?;
        let n: u32 = (&v)
            .try_into()
            .map_err(|_| WinError::from(windows::Win32::Foundation::E_FAIL))?;
        Ok(n as u8)
    }

    unsafe fn set_inner(&self, value: u8) -> WinResult<()> {
        let enumerator = self.services.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from("SELECT * FROM WmiMonitorBrightnessMethods"),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )?;

        let mut class_obj: Option<IWbemClassObject> = None;
        self.services.GetObject(
            &BSTR::from("WmiMonitorBrightnessMethods"),
            WBEM_GENERIC_FLAG_TYPE(0),
            None,
            Some(&mut class_obj),
            None,
        )?;
        let class_obj =
            class_obj.ok_or_else(|| WinError::from(windows::Win32::Foundation::E_FAIL))?;
        let mut in_class: Option<IWbemClassObject> = None;
        class_obj.GetMethod(w!("WmiSetBrightness"), 0, &mut in_class, std::ptr::null_mut())?;
        let in_class =
            in_class.ok_or_else(|| WinError::from(windows::Win32::Foundation::E_FAIL))?;

        loop {
            let mut row: [Option<IWbemClassObject>; 1] = [None];
            let mut got = 0u32;
            enumerator.Next(WBEM_INFINITE, &mut row, &mut got).ok()?;
            if got == 0 {
                break;
            }
            let Some(obj) = row[0].as_ref() else { break; };
            let mut path_v = VARIANT::default();
            obj.Get(w!("__PATH"), 0, &mut path_v, None, None)?;
            let path: BSTR = (&path_v)
                .try_into()
                .map_err(|_| WinError::from(windows::Win32::Foundation::E_FAIL))?;

            let in_params = in_class.SpawnInstance(0)?;
            let timeout = VARIANT::from(1i32);
            in_params.Put(w!("Timeout"), 0, &timeout, 0)?;
            let bright = VARIANT::from(value);
            in_params.Put(w!("Brightness"), 0, &bright, 0)?;

            self.services.ExecMethod(
                &path,
                &BSTR::from("WmiSetBrightness"),
                WBEM_GENERIC_FLAG_TYPE(0),
                None,
                &in_params,
                None,
                None,
            )?;
        }
        Ok(())
    }
}

impl Backend for WmiBackend {
    fn get(&self) -> Result<u8, BrightnessError> {
        unsafe { self.get_inner() }.map_err(|e| BrightnessError::Get(format!("{e}")))
    }

    fn set(&self, value: u8) -> Result<(), BrightnessError> {
        unsafe { self.set_inner(value) }.map_err(|e| BrightnessError::Set(format!("{e}")))
    }
}
