use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ
};
use tracing::{info, error};

pub fn set_startup_registry(enabled: bool) -> Result<(), &'static str> {
    unsafe {
        let sub_key: Vec<u16> = OsStr::new("Software\\Microsoft\\Windows\\CurrentVersion\\Run")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
            
        let value_name: Vec<u16> = OsStr::new("SoundToTextRealTime")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let mut h_key = HKEY::default();
        
        let open_status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(sub_key.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut h_key
        );

        if open_status.is_err() {
            return Err("Failed to open Registry Key");
        }

        if enabled {
            // Get current executable path
            let current_exe = std::env::current_exe().map_err(|_| "Failed to get current executable path")?;
            let path_str = current_exe.to_string_lossy().to_string();
            let path_wide: Vec<u16> = OsStr::new(&path_str)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
                
            let set_status = RegSetValueExW(
                h_key,
                windows::core::PCWSTR(value_name.as_ptr()),
                0,
                REG_SZ,
                Some(std::slice::from_raw_parts(path_wide.as_ptr() as *const u8, path_wide.len() * 2))
            );
            
            let _ = RegCloseKey(h_key);
            
            if set_status.is_ok() {
                info!("Registered application in Windows Registry auto-start.");
                Ok(())
            } else {
                error!("Failed to write Registry key.");
                Err("Failed to set Registry value")
            }
        } else {
            let del_status = RegDeleteValueW(h_key, windows::core::PCWSTR(value_name.as_ptr()));
            let _ = RegCloseKey(h_key);
            
            if del_status.is_ok() || del_status.0 == 2 { // 2 = ERROR_FILE_NOT_FOUND (if it wasn't set)
                info!("Removed application from Windows Registry auto-start.");
                Ok(())
            } else {
                error!("Failed to delete Registry key.");
                Err("Failed to delete Registry value")
            }
        }
    }
}
