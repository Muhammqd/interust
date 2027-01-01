//! Interust for Android. Everything the user sees except the websites is worked out here; the few Java
//! files in ../java only pass on what happens (`event`) and paint what they are told (`draw`).

#![cfg_attr(test, allow(dead_code))]

mod app;
mod groups;
mod guard;
mod keys;
mod look;
mod motion;
mod news;
mod night;
mod pen;
mod tint;
mod tongue;
mod usual;
// the same files that Interust for Windows is made of
#[path = "../../src/blocklist.rs"]
mod blocklist;
#[path = "../../src/guess.rs"]
mod guess;
#[path = "../../src/icons.rs"]
#[allow(dead_code)]
mod icons;
#[path = "../../src/lists.rs"]
mod lists;
#[path = "../../src/passwords.rs"]
#[allow(dead_code)]
mod passwords;
#[path = "../../src/popups.rs"]
#[allow(dead_code)]
mod popups;
#[path = "../../src/shared.rs"]
#[allow(dead_code)]
mod shared;
#[path = "../../src/siteicon.rs"]
mod siteicon;
#[path = "../../src/translate.rs"]
#[allow(dead_code)]
mod translate;
#[path = "../../src/values.rs"]
#[allow(dead_code)]
mod values;

use shared::host_of;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, OnceLock, RwLock};

use jni::objects::{GlobalRef, JByteArray, JClass, JValue};
use jni::{JNIEnv, JavaVM};
use serde_json::{json, Value};

pub use app::App;

static APP: Mutex<Option<App>> = Mutex::new(None);

/// What the pages may not load: ads, trackers, and the websites where nothing is blocked. The pages ask
/// from threads of their own while the rest works, so this lies apart from `APP`.
static BLOCK: RwLock<(bool, bool, Vec<String>)> = RwLock::new((true, true, Vec::new()));
pub(crate) fn set_block(ads: bool, trackers: bool, off: Vec<String>) {
    *BLOCK.write().unwrap_or_else(|e| e.into_inner()) = (ads, trackers, off);
}
fn stops(url: &[u8], page: &[u8]) -> bool {
    let (Ok(url), Ok(page)) = (std::str::from_utf8(url), std::str::from_utf8(page)) else { return false };
    let b = BLOCK.read().unwrap_or_else(|e| e.into_inner());
    !b.2.contains(&host_of(page)) && blocklist::stops(url, page, b.0, b.1)
}

/// One thing that happened, as JSON; the answer says what Android has to do. A mistake in here must
/// not take the whole program along, so it ends here.
fn event(raw: &[u8]) -> Vec<u8> {
    let said = catch_unwind(AssertUnwindSafe(|| {
        let v: Value = serde_json::from_slice(raw).unwrap_or_default();
        let mut app = APP.lock().unwrap_or_else(|e| e.into_inner());
        if v["c"] == "start" {
            // Android can close the window and keep the program: then all goes on as it was
            let app = app.get_or_insert_with(|| App::new(v["dir"].as_str().unwrap_or("").into(), v["private"] == true));
            app.windows_gone();
        }
        if v["c"] == "boot" {
            // no window: Android has woken us for the downloads that wait
            app.get_or_insert_with(|| App::new(v["dir"].as_str().unwrap_or("").into(), false)).asleep(&v);
        }
        app.as_mut().map(|a| a.event(&v)).unwrap_or_default()
    }));
    said.unwrap_or_else(|_| json!({"failed": true})).to_string().into_bytes()
}
/// The file with exported passwords that the user has chosen.
fn hand(raw: &[u8]) -> Vec<u8> {
    let said = catch_unwind(AssertUnwindSafe(|| APP.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(|a| a.keys_file(raw)).unwrap_or_default()));
    said.unwrap_or_else(|_| json!({"failed": true})).to_string().into_bytes()
}

/// The way back into Java, to `Core.shut` and `Core.open`: only Android can lock the passwords.
static JAVA: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();
fn know(env: &JNIEnv, class: &JClass) {
    if JAVA.get().is_none() {
        if let (Ok(vm), Ok(c)) = (env.get_java_vm(), env.new_global_ref(class)) {
            let _ = JAVA.set((vm, c));
            let _ = passwords::LOCK.set((|b| turn("shut", b), |b| turn("open", b)));
        }
    }
}
fn turn(how: &str, b: &[u8]) -> Option<Vec<u8>> {
    let (vm, class) = JAVA.get()?;
    let mut env = vm.get_env().ok()?;
    let a = env.byte_array_from_slice(b).ok()?;
    let r = env.call_static_method(<&JClass>::from(class.as_obj()), how, "([B)[B", &[JValue::Object(&a)]).and_then(|v| v.l());
    // our copy over there is not needed any more
    let _ = env.set_byte_array_region(&a, 0, &vec![0i8; b.len()]);
    let Ok(r) = r else {
        let _ = env.exception_clear();
        return None;
    };
    if r.is_null() {
        return None;
    }
    let r = JByteArray::from(r);
    let v = env.convert_byte_array(&r).ok()?;
    let _ = env.set_byte_array_region(&r, 0, &vec![0i8; v.len()]);
    Some(v)
}

fn draw() -> Vec<u8> {
    catch_unwind(|| APP.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(App::draw).unwrap_or_default()).unwrap_or_default()
}

#[no_mangle]
pub extern "system" fn Java_io_github_muhammqd_interust_Core_event<'a>(env: JNIEnv<'a>, class: JClass<'a>, v: JByteArray<'a>) -> JByteArray<'a> {
    know(&env, &class);
    let raw = env.convert_byte_array(&v).unwrap_or_default();
    env.byte_array_from_slice(&event(&raw)).unwrap_or_default()
}
#[no_mangle]
pub extern "system" fn Java_io_github_muhammqd_interust_Core_draw<'a>(env: JNIEnv<'a>, _: JClass<'a>) -> JByteArray<'a> {
    env.byte_array_from_slice(&draw()).unwrap_or_default()
}
#[no_mangle]
pub extern "system" fn Java_io_github_muhammqd_interust_Core_hand<'a>(env: JNIEnv<'a>, _: JClass<'a>, v: JByteArray<'a>) -> JByteArray<'a> {
    let mut raw = env.convert_byte_array(&v).unwrap_or_default();
    let r = hand(&raw);
    passwords::wipe(&mut raw);
    env.byte_array_from_slice(&r).unwrap_or_default()
}
/// Memory that was freed lies around for the next use; this gives it back to Android at once.
#[no_mangle]
pub extern "system" fn Java_io_github_muhammqd_interust_Core_purge<'a>(_: JNIEnv<'a>, _: JClass<'a>) {
    #[cfg(target_os = "android")]
    {
        extern "C" {
            fn mallopt(what: std::ffi::c_int, value: std::ffi::c_int) -> std::ffi::c_int;
        }
        // M_PURGE_ALL (since Android 14), else M_PURGE (since 9); older ones answer 0 and do nothing
        // SAFETY: a function of Android's C library since Android 8, with two numbers and no memory of ours.
        unsafe {
            if mallopt(-104, 0) == 0 {
                mallopt(-101, 0);
            }
        }
    }
}
/// May this page not load that address?
#[no_mangle]
pub extern "system" fn Java_io_github_muhammqd_interust_Core_stops<'a>(env: JNIEnv<'a>, _: JClass<'a>, url: JByteArray<'a>, page: JByteArray<'a>) -> jni::sys::jboolean {
    let get = |v: &JByteArray| env.convert_byte_array(v).unwrap_or_default();
    let (url, page) = (get(&url), get(&page));
    catch_unwind(|| stops(&url, &page)).unwrap_or(false) as _
}
