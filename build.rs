//! 构建脚本：仅在交叉编译 Windows 目标时，用 windres 把图标与版本信息编进 exe。

use std::path::PathBuf;
use std::process::Command;

fn main() {
    // 构建日期：界面页脚与版本信息里显示，本机没 date 命令时回退到固定值
    let date = Command::new(if cfg!(windows) { "cmd" } else { "date" })
        .args(if cfg!(windows) { vec!["/c", "echo %DATE%"] } else { vec!["+%Y-%m-%d"] })
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "2026-12-26".to_string());
    println!("cargo:rustc-env=BUILD_DATE={date}");

    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=assets/app.ico");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let obj = out_dir.join("app_res.o");


    // 允许通过环境变量覆盖 windres 路径，默认使用 mingw 前缀命令
    let windres = std::env::var("WINDRES").unwrap_or_else(|_| "x86_64-w64-mingw32-windres".to_string());

    // MSVC 目标需要显式指定 COFF 机器类型，否则 lld-link 会报 machine type mismatch
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default() == "msvc";

    let mut cmd = Command::new(&windres);
    if msvc {
        cmd.arg("--target").arg("pe-x86-64");
    }
    let status = cmd
        .arg("app.rc")
        .arg("-O")
        .arg("coff")
        .arg("-o")
        .arg(&obj)
        .status()
        .unwrap_or_else(|e| panic!("无法执行 {}: {e}（需要 windres，Linux 上可装 binutils-mingw-w64-x86-64，或用 WINDRES 指定路径）", windres));
    assert!(status.success(), "windres 编译资源失败");

    println!("cargo:rustc-link-arg={}", obj.display());
}
