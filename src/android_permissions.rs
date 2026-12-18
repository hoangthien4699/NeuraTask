use std::{
    io::{self, Read},
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Deserialize, Serialize)]
struct Scope {
    worktree: PathBuf,
    device: Option<Device>,
}

#[derive(Deserialize, Serialize)]
struct Device {
    adb: String,
    serial: String,
}

pub fn configure(command: &mut Command, dir: &Path, device: Option<(&Path, &str)>) -> Result<()> {
    let scope = Scope {
        worktree: dir.canonicalize()?,
        device: device.map(|(adb, serial)| Device {
            adb: bash_path(adb),
            serial: serial.to_owned(),
        }),
    };
    let executable = bash_path(&std::env::current_exe()?);
    let scope = serde_json::to_string(&scope)?;
    let hook = format!(
        "{} --android-permission-hook {}",
        shell_words::quote(&executable),
        shell_words::quote(&scope)
    );
    let settings = json!({"hooks":{"PreToolUse":[{
        "matcher":"Bash","hooks":[{"type":"command","command":hook,"timeout":5}]
    }]}});
    command.args(["--settings", &settings.to_string()]);
    Ok(())
}

fn bash_path(path: &Path) -> String {
    if cfg!(windows) {
        path.to_string_lossy().replace('\\', "/")
    } else {
        path.to_string_lossy().into_owned()
    }
}

pub fn run_hook(scope: &str) {
    let decision = (|| -> Option<Value> {
        let scope: Scope = serde_json::from_str(scope).ok()?;
        let event: Value = serde_json::from_reader(io::stdin().lock().take(64 * 1024)).ok()?;
        approve(&scope, &event)
    })();
    if let Some(decision) = decision {
        println!("{decision}");
    }
}

fn approve(scope: &Scope, event: &Value) -> Option<Value> {
    if event["hook_event_name"] != "PreToolUse"
        || event["tool_name"] != "Bash"
        || Path::new(event["cwd"].as_str()?).canonicalize().ok()? != scope.worktree
    {
        return None;
    }
    let command = event["tool_input"]["command"].as_str()?;
    // The shell is already in the task worktree. Drop a redundant cd without
    // approving any other directory change or combining shell operations.
    let command = if let Some((prefix, command)) = command.split_once(" && ") {
        if prefix.contains(['\n', '\r', '$', '`']) {
            return None;
        }
        let words = shell_words::split(prefix).ok()?;
        let [cd, path] = words.as_slice() else {
            return None;
        };
        let path = Path::new(path);
        if cd != "cd" || !path.is_absolute() || path.canonicalize().ok()? != scope.worktree {
            return None;
        }
        command
    } else {
        command
    };
    if command.contains([
        '\n', '\r', '$', '`', '&', '|', ';', '>', '<', '(', ')', '*', '?',
    ]) {
        return None;
    }
    let mut words = shell_words::split(command).ok()?;
    let (program, args) = words.split_first_mut()?;
    if let Some(device) = &scope.device {
        if !matches!(program.as_str(), "adb" | "adb.exe") && program != &device.adb {
            return None;
        }
        let args = args.iter().map(String::as_str).collect::<Vec<_>>();
        if !matches!(args.as_slice(), ["-s", serial, rest @ ..]
            if *serial == device.serial && allowed_adb(rest))
        {
            return None;
        }
        program.clone_from(&device.adb);
    } else {
        let args = args.iter().map(String::as_str).collect::<Vec<_>>();
        if !allowed_build(&scope.worktree, program, &args) {
            return None;
        }
    }
    let mut input = event["tool_input"].clone();
    input["command"] = json!(shell_words::join(words));
    input["run_in_background"] = json!(false);
    Some(json!({"hookSpecificOutput":{
        "hookEventName":"PreToolUse",
        "permissionDecision":"allow",
        "permissionDecisionReason":"NeuraTask approved this Android command for the current task.",
        "updatedInput":input
    }}))
}

fn allowed_build(worktree: &Path, program: &str, args: &[&str]) -> bool {
    if program == "flutter" {
        let ["build", "apk", flags @ ..] = args else {
            return false;
        };
        return worktree.join("pubspec.yaml").is_file() && flutter_flags(flags);
    }
    let mut flags = args;
    match program {
        "./gradlew" | "./gradlew.bat" => {}
        "./android/gradlew" | "./android/gradlew.bat" => {
            let ["-p", "android", rest @ ..] = args else {
                return false;
            };
            flags = rest;
        }
        _ => return false,
    }
    let Ok(wrapper) = worktree.join(program).canonicalize() else {
        return false;
    };
    if !wrapper.starts_with(worktree) || !wrapper.is_file() {
        return false;
    }
    let mut tasks = flags.iter().copied().filter(|arg| {
        !matches!(
            *arg,
            "--offline"
                | "--console=plain"
                | "--no-daemon"
                | "--rerun-tasks"
                | "--no-build-cache"
                | "-q"
        )
    });
    let Some(task) = tasks.next() else {
        return false;
    };
    let mut segments = task.trim_start_matches(':').rsplit(':');
    let Some(variant) = segments
        .next()
        .and_then(|task| task.strip_prefix("assemble"))
    else {
        return false;
    };
    !variant.is_empty() && name(variant) && segments.all(name) && tasks.next().is_none()
}

fn name(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with('-')
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn flutter_flags(mut args: &[&str]) -> bool {
    while !args.is_empty() {
        args = match args {
            ["--debug" | "--profile" | "--release" | "--no-pub", rest @ ..] => rest,
            ["--flavor", flavor, rest @ ..] if name(flavor) => rest,
            _ => return false,
        };
    }
    true
}

fn allowed_adb(args: &[&str]) -> bool {
    const UI_XML: &str = "/sdcard/neuratask-window.xml";
    let coordinates = |values: &[&str]| values.iter().all(|s| s.parse::<u16>().is_ok());
    match args {
        ["get-state"]
        | ["shell", "getprop", "sys.boot_completed" | "ro.build.version.sdk" | "ro.product.model"]
        | ["shell", "wm", "size"]
        | ["shell", "uiautomator", "dump", UI_XML]
        | ["exec-out" | "shell", "cat", UI_XML]
        | ["shell", "dumpsys", "activity", "activities"]
        | ["shell", "input", "keyevent", "4" | "66" | "KEYCODE_BACK" | "KEYCODE_ENTER"] => true,
        ["shell", "input", "tap", values @ ..] if values.len() == 2 => coordinates(values),
        ["shell", "input", "swipe", values @ ..] if matches!(values.len(), 4 | 5) => {
            coordinates(values)
        }
        ["shell", "input", "text", value] => {
            !value.is_empty()
                && !value.starts_with('-')
                && value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-%".contains(&b))
        }
        ["shell", "am", "start", "-W", "-n", component]
        | ["shell", "am", "start", "-n", component] => {
            component
                .split_once('/')
                .is_some_and(|(package, activity)| {
                    package.contains('.')
                        && package.split('.').all(name)
                        && activity.trim_start_matches('.').split('.').all(name)
                })
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approvals_are_limited_to_the_stage_worktree_and_selected_device() -> Result<()> {
        let root = crate::engine::home().join("android-approvals");
        std::fs::create_dir_all(root.join("android"))?;
        std::fs::write(root.join("gradlew"), "")?;
        std::fs::write(root.join("android/gradlew"), "")?;
        std::fs::write(root.join("pubspec.yaml"), "name: fixture")?;
        let root = root.canonicalize()?;
        let build = Scope {
            worktree: root.clone(),
            device: None,
        };
        let qa = Scope {
            worktree: root.clone(),
            device: Some(Device {
                adb: "/Android SDK/adb".into(),
                serial: "emulator-5554".into(),
            }),
        };
        let event = |cmd: &str| {
            json!({
                "hook_event_name":"PreToolUse","tool_name":"Bash","cwd":root,
                "tool_input":{"command":cmd,"timeout":123000,"run_in_background":true}
            })
        };

        for cmd in [
            "./gradlew :app:assembleDebug --offline --console=plain",
            "./android/gradlew -p android :app:assembleDemoRelease --rerun-tasks",
            "flutter build apk --flavor demo --debug",
        ] {
            assert!(approve(&build, &event(cmd)).is_some(), "{cmd}");
        }
        let wrapped = format!(
            "cd {} && ./gradlew :app:assembleDebug --rerun-tasks",
            shell_words::quote(root.to_str().unwrap())
        );
        let approved = approve(&build, &event(&wrapped)).unwrap();
        assert_eq!(
            approved["hookSpecificOutput"]["updatedInput"]["command"],
            "./gradlew :app:assembleDebug --rerun-tasks"
        );
        assert!(approve(&build, &event(&format!("{wrapped} && git push"))).is_none());
        assert!(approve(&build, &event("cd / && ./gradlew :app:assembleDebug")).is_none());
        for cmd in [
            "./gradlew :app:assembleDebug -I custom.gradle",
            "./gradlew :app:assembleDebug publish",
            "./gradlew :app:assembleDebug && git push",
            "./gradlew :app:assembleDebug --project-dir ..",
            "adb -s emulator-5554 shell input tap 40 60",
        ] {
            assert!(approve(&build, &event(cmd)).is_none(), "{cmd}");
        }
        let tap = approve(&qa, &event("adb -s emulator-5554 shell input tap 40 60")).unwrap();
        let input = &tap["hookSpecificOutput"]["updatedInput"];
        assert_eq!(
            input["command"],
            "'/Android SDK/adb' -s emulator-5554 shell input tap 40 60"
        );
        assert_eq!(input["timeout"], 123000);
        assert_eq!(input["run_in_background"], false);
        assert!(approve(
            &qa,
            &event("adb -s emulator-5554 shell uiautomator dump /sdcard/neuratask-window.xml")
        )
        .is_some());
        for cmd in [
            "adb -s emulator-5556 shell input tap 40 60",
            "adb -s emulator-5554 shell input text 'hello;reboot'",
            "adb -s emulator-5554 shell input tap $(id) 60",
            "adb -s emulator-5554 shell reboot",
            "adb shell input tap 40 60",
            "./gradlew :app:assembleDebug",
        ] {
            assert!(approve(&qa, &event(cmd)).is_none(), "{cmd}");
        }
        let mut outside = event("adb -s emulator-5554 shell input tap 40 60");
        outside["cwd"] = json!(root.parent().unwrap());
        assert!(approve(&qa, &outside).is_none());
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
