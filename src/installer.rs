//! Hands a downloaded package to the system installer.

use std::path::Path;

/// Where the pieces of the Android activity are, set once at startup.
#[cfg(target_os = "android")]
static ANDROID: std::sync::OnceLock<(usize, usize)> = std::sync::OnceLock::new();

#[cfg(target_os = "android")]
pub fn init_android(vm: *mut std::ffi::c_void, activity: *mut std::ffi::c_void) {
    let _ = ANDROID.set((vm as usize, activity as usize));
}

/// Runs a JNI call on the activity of the app.
#[cfg(target_os = "android")]
pub fn with_activity<T>(
    call: impl FnOnce(&mut jni::JNIEnv, &jni::objects::JObject) -> jni::errors::Result<T>,
) -> Result<T, String> {
    use jni::objects::JObject;

    let &(vm, activity) = ANDROID.get().ok_or("Android is not ready")?;
    let run = || -> jni::errors::Result<T> {
        // SAFETY: both pointers come from the running activity and stay valid
        // for the whole life of the process.
        let vm = unsafe { jni::JavaVM::from_raw(vm as *mut _)? };
        let activity = unsafe { JObject::from_raw(activity as jni::sys::jobject) };
        let mut env = vm.attach_current_thread()?;
        let result = call(&mut env, &activity);
        if result.is_err() {
            // A pending Java exception would crash the next JNI call.
            env.exception_clear()?;
        }
        result
    };
    run().map_err(|e| e.to_string())
}

/// Shows the installer popup for `package`. On Android the file must be the one
/// served by `UpdateProvider`, so `package` is only used by desktop systems.
#[cfg(target_os = "android")]
pub fn open(_package: &Path) -> Result<(), String> {
    use jni::objects::JValue;

    const URI: &str = "content://io.github.ikerplays.spark.update/update.apk";
    const MIME: &str = "application/vnd.android.package-archive";
    const READ_PERMISSION: i32 = 0x0000_0001;
    const NEW_TASK: i32 = 0x1000_0000;

    with_activity(|env, activity| {
        let text = env.new_string(URI)?;
        let uri = env
            .call_static_method(
                "android/net/Uri",
                "parse",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&text)],
            )?
            .l()?;
        let action = env.new_string("android.intent.action.VIEW")?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&action)],
        )?;
        let mime = env.new_string(MIME)?;
        env.call_method(
            &intent,
            "setDataAndType",
            "(Landroid/net/Uri;Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&uri), JValue::Object(&mime)],
        )?;
        env.call_method(
            &intent,
            "addFlags",
            "(I)Landroid/content/Intent;",
            &[JValue::Int(READ_PERMISSION | NEW_TASK)],
        )?;
        env.call_method(
            activity,
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[JValue::Object(&intent)],
        )
        .map(|_| ())
    })
}

#[cfg(windows)]
pub fn open(package: &Path) -> Result<(), String> {
    std::process::Command::new(package)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
pub fn open(package: &Path) -> Result<(), String> {
    let mut child = std::process::Command::new("open")
        .arg(package)
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(not(any(windows, target_os = "macos", target_os = "android")))]
pub fn open(_package: &Path) -> Result<(), String> {
    Err("this system has no installer".into())
}
