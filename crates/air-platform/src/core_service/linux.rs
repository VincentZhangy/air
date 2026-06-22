use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;

use air_error::{AppResult, PlatformError};

use super::types::{CoreServicePaths, CoreServiceSnapshot};

const SYSTEMD_SERVICE_NAME: &str = "air-core.service";

/// 查询 systemd 用户服务状态：是否已安装、是否正在运行。
pub(super) fn query_systemd_service() -> AppResult<CoreServiceSnapshot> {
    let output = Command::new("systemctl")
        .args(["--user", "is-enabled", SYSTEMD_SERVICE_NAME])
        .output()
        .map_err(|error| {
            PlatformError::OperationFailed(format!("执行 systemctl is-enabled 失败: {error}"))
        })?;

    let installed = output.status.success();
    if !installed {
        return Ok(CoreServiceSnapshot {
            installed: false,
            running: false,
        });
    }

    let output = Command::new("systemctl")
        .args(["--user", "is-active", SYSTEMD_SERVICE_NAME])
        .output()
        .map_err(|error| {
            PlatformError::OperationFailed(format!("执行 systemctl is-active 失败: {error}"))
        })?;

    Ok(CoreServiceSnapshot {
        installed: true,
        running: output.status.success(),
    })
}

/// 启动 systemd 用户服务。
pub(super) fn start_systemd_service() -> AppResult<()> {
    let status = Command::new("systemctl")
        .args(["--user", "start", SYSTEMD_SERVICE_NAME])
        .status()
        .map_err(|error| {
            PlatformError::OperationFailed(format!("执行 systemctl start 失败: {error}"))
        })?;

    if !status.success() {
        return Err(
            PlatformError::OperationFailed(format!("启动 systemd 用户服务失败: {status}")).into(),
        );
    }

    tracing::info!("systemd user service started");
    Ok(())
}

/// 停止 systemd 用户服务。
pub(super) fn stop_systemd_service() -> AppResult<()> {
    let status = Command::new("systemctl")
        .args(["--user", "stop", SYSTEMD_SERVICE_NAME])
        .status()
        .map_err(|error| {
            PlatformError::OperationFailed(format!("执行 systemctl stop 失败: {error}"))
        })?;

    if !status.success() {
        return Err(
            PlatformError::OperationFailed(format!("停止 systemd 用户服务失败: {status}")).into(),
        );
    }

    tracing::info!("systemd user service stopped");
    Ok(())
}

/// 安装 systemd 用户服务：写入 .service 文件并启用。
pub(super) fn install_systemd_service(paths: &CoreServicePaths) -> AppResult<()> {
    paths.init()?;

    let service_path = systemd_user_service_path()?;
    let service_contents = generate_systemd_service_file(paths)?;

    // 原子写入 service 文件
    if let Some(parent) = service_path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            PlatformError::OperationFailed(format!("创建 systemd 用户服务目录失败: {error}"))
        })?;
    }

    let tmp_path = service_path.with_extension("service.tmp");
    let mut file = fs::File::create(&tmp_path).map_err(|error| {
        PlatformError::OperationFailed(format!("创建 service 临时文件失败: {error}"))
    })?;
    file.write_all(service_contents.as_bytes())
        .map_err(|error| {
            PlatformError::OperationFailed(format!("写入 service 文件失败: {error}"))
        })?;
    drop(file);

    fs::rename(&tmp_path, &service_path).map_err(|error| {
        PlatformError::OperationFailed(format!("替换 service 文件失败: {error}"))
    })?;

    // 重新加载 systemd 配置
    let status = Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .status()
        .map_err(|error| {
            PlatformError::OperationFailed(format!("执行 daemon-reload 失败: {error}"))
        })?;
    if !status.success() {
        tracing::warn!("systemctl daemon-reload returned non-zero");
    }

    // 启用服务（开机自启）
    let status = Command::new("systemctl")
        .args(["--user", "enable", SYSTEMD_SERVICE_NAME])
        .status()
        .map_err(|error| {
            PlatformError::OperationFailed(format!("启用 systemd 服务失败: {error}"))
        })?;
    if !status.success() {
        tracing::warn!("systemctl enable returned non-zero");
    }

    tracing::info!(path = %service_path.display(), "systemd user service installed");
    Ok(())
}

/// 卸载 systemd 用户服务：停止、禁用并删除 .service 文件。
pub(super) fn uninstall_systemd_service() -> AppResult<()> {
    // 先停止服务
    let _ = stop_systemd_service();

    // 禁用服务
    let status = Command::new("systemctl")
        .args(["--user", "disable", SYSTEMD_SERVICE_NAME])
        .status()
        .map_err(|error| {
            PlatformError::OperationFailed(format!("禁用 systemd 服务失败: {error}"))
        })?;
    if !status.success() {
        tracing::warn!("systemctl disable returned non-zero");
    }

    // 删除 service 文件
    let service_path = systemd_user_service_path()?;
    if service_path.exists() {
        fs::remove_file(&service_path).map_err(|error| {
            PlatformError::OperationFailed(format!("删除 service 文件失败: {error}"))
        })?;
    }

    // 重新加载 systemd 配置
    let _ = Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .status();

    tracing::info!(path = %service_path.display(), "systemd user service uninstalled");
    Ok(())
}

fn systemd_user_service_path() -> AppResult<PathBuf> {
    let base_dirs = directories::BaseDirs::new()
        .ok_or_else(|| PlatformError::OperationFailed("无法获取用户配置目录".into()))?;
    Ok(base_dirs
        .config_dir()
        .join("systemd")
        .join("user")
        .join(SYSTEMD_SERVICE_NAME))
}

/// 生成 systemd 用户服务文件内容。
///
/// 使用 `air --air-mihomo-service` 作为 ExecStart，与 Windows 服务模式保持一致；
/// 由 air 自身的 service worker 负责启动和管理 mihomo 进程。
fn generate_systemd_service_file(paths: &CoreServicePaths) -> AppResult<String> {
    let exe = std::env::current_exe().map_err(|error| {
        PlatformError::OperationFailed(format!("读取当前程序路径失败: {error}"))
    })?;

    Ok(format!(
        "[Unit]\n\
         Description=Air Mihomo Core Service\n\
         After=network-online.target\n\
         Wants=network-online.target\n\
         \n\
         [Service]\n\
         Type=simple\n\
         ExecStart={} --air-mihomo-service {} {} {}\n\
         WorkingDirectory={}\n\
         Restart=on-failure\n\
         RestartSec=5\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n",
        exe.display(),
        paths.config_dir.display(),
        paths.data_dir.display(),
        paths.cache_dir.display(),
        paths.config_dir.display(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn systemd_service_file_contains_required_sections() {
        let paths = CoreServicePaths::from_base_dirs(
            Path::new("/tmp/air/config"),
            Path::new("/tmp/air/data"),
            Path::new("/tmp/air/cache"),
        );

        let contents = generate_systemd_service_file(&paths).unwrap();

        assert!(contents.contains("[Unit]"));
        assert!(contents.contains("[Service]"));
        assert!(contents.contains("[Install]"));
        assert!(contents.contains("ExecStart="));
        assert!(contents.contains("--air-mihomo-service"));
    }

    #[test]
    fn systemd_service_path_is_under_user_config() {
        let path = systemd_user_service_path().unwrap();
        assert!(path.to_string_lossy().contains("systemd/user"));
        assert!(path.to_string_lossy().ends_with("air-core.service"));
    }
}
