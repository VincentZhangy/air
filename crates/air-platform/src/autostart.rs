use air_error::AppResult;
#[cfg(not(target_os = "linux"))]
use air_error::PlatformError;

#[cfg(any(windows, test))]
use std::path::Path;

pub const AUTOSTART_APP_NAME: &str = "Air";

/// 同步当前用户的开机自启状态。
///
/// 自启只负责让系统登录后启动 Air，不携带“静默启动”等 UI 行为参数；
/// 启动后是否隐藏到托盘由 `AppSettings::silent_start` 独立控制。
pub fn set_enabled(enabled: bool) -> AppResult<()> {
    set_enabled_impl(enabled)
}

#[cfg(windows)]
fn set_enabled_impl(enabled: bool) -> AppResult<()> {
    let exe = if enabled {
        Some(std::env::current_exe().map_err(|error| {
            PlatformError::OperationFailed(format!("读取当前程序路径失败: {error}"))
        })?)
    } else {
        None
    };
    windows::set_current_user_run_value(AUTOSTART_APP_NAME, exe.as_deref())
}

#[cfg(target_os = "linux")]
fn set_enabled_impl(enabled: bool) -> AppResult<()> {
    linux::set_autostart(enabled)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn set_enabled_impl(enabled: bool) -> AppResult<()> {
    if enabled {
        Err(PlatformError::Unsupported("当前平台尚未接入开机自启".into()).into())
    } else {
        Ok(())
    }
}

#[cfg(any(windows, test))]
pub(crate) fn autostart_command_for_exe(exe: &Path) -> String {
    air_platform::privilege::join_windows_args(&[exe.to_string_lossy().to_string()])
}

#[cfg(windows)]
mod windows {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
        RegCreateKeyExW, RegDeleteValueW, RegSetValueExW,
    };

    use air_error::{AppResult, PlatformError};

    const RUN_KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    pub(super) fn set_current_user_run_value(name: &str, exe: Option<&Path>) -> AppResult<()> {
        let key = RunKey::open()?;
        let name = wide_null(name);
        match exe {
            Some(exe) => {
                let command = super::autostart_command_for_exe(exe);
                let bytes = wide_null(&command)
                    .into_iter()
                    .flat_map(u16::to_le_bytes)
                    .collect::<Vec<_>>();
                let status = unsafe {
                    RegSetValueExW(
                        key.handle,
                        name.as_ptr(),
                        0,
                        REG_SZ,
                        bytes.as_ptr(),
                        bytes.len() as u32,
                    )
                };
                if status != 0 {
                    return Err(PlatformError::OperationFailed(format!(
                        "写入开机自启注册表失败: {status}"
                    ))
                    .into());
                }
            }
            None => {
                let status = unsafe { RegDeleteValueW(key.handle, name.as_ptr()) };
                // 删除不存在的 Run 项应视为已关闭，避免 UI 反复报错。
                if status != 0 && status != windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND {
                    return Err(PlatformError::OperationFailed(format!(
                        "删除开机自启注册表失败: {status}"
                    ))
                    .into());
                }
            }
        }
        Ok(())
    }

    struct RunKey {
        handle: HKEY,
    }

    impl RunKey {
        fn open() -> AppResult<Self> {
            let mut handle: HKEY = std::ptr::null_mut();
            let path = wide_null(RUN_KEY_PATH);
            let status = unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    path.as_ptr(),
                    0,
                    std::ptr::null_mut(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_SET_VALUE,
                    std::ptr::null(),
                    &mut handle,
                    std::ptr::null_mut(),
                )
            };
            if status != 0 {
                return Err(PlatformError::OperationFailed(format!(
                    "打开开机自启注册表失败: {status}"
                ))
                .into());
            }
            Ok(Self { handle })
        }
    }

    impl Drop for RunKey {
        fn drop(&mut self) {
            unsafe {
                RegCloseKey(self.handle);
            }
        }
    }

    fn wide_null(value: impl AsRef<OsStr>) -> Vec<u16> {
        value
            .as_ref()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::fs;
    use std::io::Write;
    use std::path::{Path, PathBuf};

    use air_error::{AppResult, PlatformError};

    const AUTOSTART_DESKTOP_FILENAME: &str = "air.desktop";

    /// 通过 XDG Autostart 规范管理开机自启：在 ~/.config/autostart/ 写入或删除 .desktop 文件。
    pub(super) fn set_autostart(enabled: bool) -> AppResult<()> {
        let desktop_path = autostart_desktop_file_path()?;
        if enabled {
            write_autostart_desktop_file(&desktop_path)
        } else {
            remove_autostart_desktop_file(&desktop_path)
        }
    }

    fn autostart_desktop_file_path() -> AppResult<PathBuf> {
        let base_dirs = directories::BaseDirs::new()
            .ok_or_else(|| PlatformError::OperationFailed("无法获取用户配置目录".into()))?;
        Ok(base_dirs
            .config_dir()
            .join("autostart")
            .join(AUTOSTART_DESKTOP_FILENAME))
    }

    fn write_autostart_desktop_file(path: &Path) -> AppResult<()> {
        let exe = std::env::current_exe().map_err(|error| {
            PlatformError::OperationFailed(format!("读取当前程序路径失败: {error}"))
        })?;

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                PlatformError::OperationFailed(format!("创建 autostart 目录失败: {error}"))
            })?;
        }

        let contents = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Air\n\
             Exec={}\n\
             Hidden=false\n\
             NoDisplay=false\n\
             X-GNOME-Autostart-enabled=true\n\
             Comment=Air mihomo 管理器\n",
            exe.display()
        );

        // 先写入临时文件再 rename，保证原子性，避免写入中断导致损坏的 .desktop 文件。
        let tmp_path = path.with_extension("desktop.tmp");
        let mut file = fs::File::create(&tmp_path).map_err(|error| {
            PlatformError::OperationFailed(format!("创建 autostart 临时文件失败: {error}"))
        })?;
        file.write_all(contents.as_bytes()).map_err(|error| {
            PlatformError::OperationFailed(format!("写入 autostart 临时文件失败: {error}"))
        })?;
        drop(file);

        fs::rename(&tmp_path, path).map_err(|error| {
            PlatformError::OperationFailed(format!("替换 autostart 文件失败: {error}"))
        })?;

        tracing::info!(path = %path.display(), "autostart desktop file written");
        Ok(())
    }

    fn remove_autostart_desktop_file(path: &Path) -> AppResult<()> {
        if !path.exists() {
            return Ok(());
        }
        fs::remove_file(path).map_err(|error| {
            PlatformError::OperationFailed(format!("删除 autostart 文件失败: {error}"))
        })?;
        tracing::info!(path = %path.display(), "autostart desktop file removed");
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn autostart_path_is_under_user_config_dir() {
            let path = autostart_desktop_file_path().unwrap();
            assert!(path.to_string_lossy().contains("autostart"));
            assert!(path.to_string_lossy().ends_with("air.desktop"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_command_quotes_exe_without_silent_argument() {
        let command = autostart_command_for_exe(Path::new(r"C:\Program Files\Air\air.exe"));

        assert_eq!(command, r#""C:\Program Files\Air\air.exe""#);
        assert!(!command.contains("silent"));
    }
}
