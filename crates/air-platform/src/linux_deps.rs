// Linux 运行时依赖检测模块。
//
// 在应用启动时调用，检查系统托盘和权限提升所需的外部工具是否可用，
// 缺失时通过 tracing 输出安装提示，不阻断主流程。

/// 单个依赖的检测结果。
#[derive(Clone, Debug)]
pub struct DependencyCheck {
    pub name: &'static str,
    pub available: bool,
    pub install_hint: &'static str,
    pub purpose: &'static str,
}

/// 检测所有 Linux 运行时可选依赖。
///
/// 返回每个依赖的可用状态和安装提示。调用方应在启动日志中输出缺失项，
/// 帮助用户快速定位"为什么托盘不显示"或"为什么 TUN 提权失败"等问题。
pub fn check_all_dependencies() -> Vec<DependencyCheck> {
    vec![check_pkexec(), check_systemctl(), check_dbus_session()]
}

/// 检测并记录缺失依赖到 tracing 日志。
///
/// 缺失项以 warn 级别输出，包含安装命令；全部可用时以 info 级别确认。
pub fn log_dependency_status(checks: &[DependencyCheck]) {
    let mut missing = Vec::new();
    for check in checks {
        if check.available {
            tracing::info!(dependency = check.name, "linux dependency available");
        } else {
            tracing::warn!(
                dependency = check.name,
                purpose = check.purpose,
                install = check.install_hint,
                "linux dependency missing"
            );
            missing.push(check.name);
        }
    }
    if missing.is_empty() {
        tracing::info!("all linux optional dependencies are available");
    } else {
        tracing::warn!(
            missing = ?missing,
            "some linux dependencies are missing; related features may be degraded"
        );
    }
}

fn command_exists(program: &str) -> bool {
    std::process::Command::new("which")
        .arg(program)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn check_pkexec() -> DependencyCheck {
    DependencyCheck {
        name: "pkexec",
        available: command_exists("pkexec"),
        install_hint: "sudo pacman -S polkit  # Arch\nsudo apt install polkit-1  # Debian/Ubuntu\nsudo dnf install polkit  # Fedora",
        purpose: "TUN 模式权限提升和核心服务提权启动",
    }
}

fn check_systemctl() -> DependencyCheck {
    DependencyCheck {
        name: "systemctl",
        available: command_exists("systemctl"),
        install_hint: "systemd 是大多数 Linux 发行版的默认初始化系统，通常已预装",
        purpose: "内核服务安装、启动和停止",
    }
}

fn check_dbus_session() -> DependencyCheck {
    // ksni 通过 StatusNotifierItem D-Bus 协议显示托盘图标；需要可用的 D-Bus 会话总线。
    let has_dbus = std::env::var("DBUS_SESSION_BUS_ADDRESS").is_ok_and(|v| !v.is_empty());
    DependencyCheck {
        name: "dbus-session",
        available: has_dbus,
        install_hint: "确保 D-Bus 会话总线可用（大多数桌面环境自动启动）",
        purpose: "系统托盘图标显示（StatusNotifierItem D-Bus 协议）",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_all_returns_expected_dependencies() {
        let checks = check_all_dependencies();
        assert_eq!(checks.len(), 3);
        assert_eq!(checks[0].name, "pkexec");
        assert_eq!(checks[1].name, "systemctl");
        assert_eq!(checks[2].name, "dbus-session");
    }

    #[test]
    fn systemctl_is_usually_available_on_linux() {
        let check = check_systemctl();
        // systemd 是大多数 Linux 发行版的默认初始化系统
        assert!(
            check.available,
            "systemctl should be available on most Linux systems"
        );
    }
}
