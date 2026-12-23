//! Where the shell's files are. The pictures and scripts are the QML shell's (`shell/assets`,
//! `shell/gtk-switch.sh`), shared while the shell moves over: `$PARAVENT_SHELL_DIR` when set,
//! else the installed configuration's `~/.config/shojiwm/shell`.

use std::path::PathBuf;

/// The directory of the shell's files.
pub fn shell_dir() -> PathBuf {
    std::env::var_os("PARAVENT_SHELL_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::settings::config_home().join("shojiwm").join("shell"))
}

/// A file of the shell, if it is there. It looks at the disk: call it on a worker thread (the
/// spawner of `crate::spawn`, a `task`), never on the UI thread.
pub fn shell_file(name: &str) -> Option<PathBuf> {
    let path = shell_dir().join(name);
    path.exists().then_some(path)
}

/// A picture of `shell/assets`, as a path (whether it is there or not: a missing picture shows
/// nothing, and the path says what was asked for).
pub fn asset(name: &str) -> PathBuf {
    shell_dir().join("assets").join(name)
}

pub fn device_artwork(icon: &str) -> Option<&'static str> {
    let file = match icon.trim_end_matches("-symbolic") {
        "audio-headphones" | "audio-earbuds" => "icons/headphones.png",
        "audio-headset" | "audio-handsfree" => "icons/headset.png",
        "audio-speakers" | "audio-speaker" => "icons/speaker.png",
        "audio-card" => "icons/sound-card.png",
        "audio-microphone" | "audio-input-microphone" => "icons/microphone.png",
        "camera-web" | "camera-video" => "icons/webcam.png",
        "computer" | "computer-laptop" => "icons/computer.png",
        "video-display" => "icons/display.png",
        "input-mouse" | "input-touchpad" => "bluetooth-device-mouse.svg",
        "input-keyboard" => "bluetooth-device-keyboard.svg",
        "phone" | "phone-smartphone" | "phone-mobile" => "bluetooth-device-phone.svg",
        "input-gaming" | "input-gamepad" | "input-joystick" => "bluetooth-device-gamepad.svg",
        _ => return None,
    };
    Some(file)
}

/// `$XDG_RUNTIME_DIR`, else the temporary directory.
pub fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

/// `$XDG_STATE_HOME/paravent`: the notes, the notification history, the run history.
pub fn state_dir() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| crate::settings::home().map(|h| h.join(".local/state")))
        .unwrap_or_else(std::env::temp_dir)
        .join("paravent")
}
