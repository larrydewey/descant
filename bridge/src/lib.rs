//! The few native methods behind `Native.kt`. The only crate with unsafe code: the names Java looks up.
use descant_studio::{view, Studio};
use jni::objects::{JByteArray, JObject, JString};
use jni::sys::jlong;
use jni::{Env, EnvUnowned};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{atomic::Ordering, Arc, Mutex, MutexGuard, OnceLock};

struct Shared {
    studio: Mutex<Studio>,
    status: Arc<descant_studio::sound::Status>,
}
fn shared() -> &'static Shared {
    static S: OnceLock<Shared> = OnceLock::new();
    S.get_or_init(|| {
        let s = Studio::new();
        Shared {
            status: s.status.clone(),
            studio: Mutex::new(s),
        }
    })
}
fn studio() -> MutexGuard<'static, Studio> {
    // After a fault the score is still whole: edits apply completely or not at all.
    shared().studio.lock().unwrap_or_else(|e| e.into_inner())
}
type Out<T> = Result<T, jni::errors::Error>;
type Throw = jni::errors::ThrowRuntimeExAndDefault;

fn run(cmd: &str) -> String {
    catch_unwind(AssertUnwindSafe(|| studio().run(cmd))).unwrap_or_else(|_| {
        // Say so and carry on, with the score as it was before.
        let s = catch_unwind(AssertUnwindSafe(|| studio().run(r#"{"do":"look"}"#)));
        let s = s.unwrap_or_else(|_| "{}".into());
        let say = "\"error\":\"Something went wrong inside Descant. Your music is safe.\"";
        format!("{{{say}{}{}", if s == "{}" { "" } else { "," }, &s[1..])
    })
}
#[unsafe(no_mangle)]
pub extern "system" fn Java_descant_Native_run<'a>(
    mut env: EnvUnowned<'a>,
    _this: JObject<'a>,
    cmd: JString<'a>,
) -> JString<'a> {
    env.with_env(|env: &mut Env| -> Out<_> {
        let cmd = cmd.try_to_string(env)?;
        env.new_string(run(&cmd))
    })
    .resolve::<Throw>()
}
/// Laid out without holding up anything else the studio is doing.
#[unsafe(no_mangle)]
pub extern "system" fn Java_descant_Native_picture<'a>(
    mut env: EnvUnowned<'a>,
    _this: JObject<'a>,
    which: JString<'a>,
) -> JByteArray<'a> {
    env.with_env(|env: &mut Env| -> Out<_> {
        let which = which.try_to_string(env)?;
        let bytes = catch_unwind(AssertUnwindSafe(|| {
            let (score, options) = studio().plan(&which);
            let l = Arc::new(descant_engine::engrave::layout(&score, &options));
            let b = view::encode(&l, &score);
            studio().keep(&which, l);
            b
        }))
        .unwrap_or_default();
        env.byte_array_from_slice(&bytes)
    })
    .resolve::<Throw>()
}
/// Names and outlines of the music symbols, a line each, in the order pictures number them.
#[unsafe(no_mangle)]
pub extern "system" fn Java_descant_Native_symbols<'a>(
    mut env: EnvUnowned<'a>,
    _this: JObject<'a>,
) -> JString<'a> {
    env.with_env(|env: &mut Env| -> Out<_> {
        let v: Vec<String> = view::symbols()
            .iter()
            .map(|(n, d)| format!("{n} {d}"))
            .collect();
        env.new_string(v.join("\n"))
    })
    .resolve::<Throw>()
}
/// Where playing is, times four; plus 1 while playing and 2 when keys played changed the score.
#[unsafe(no_mangle)]
pub extern "system" fn Java_descant_Native_poll(_env: EnvUnowned, _this: JObject) -> jlong {
    let s = &shared().status;
    let changed = catch_unwind(AssertUnwindSafe(|| {
        shared().studio.try_lock().is_ok_and(|mut x| x.pump())
    }))
    .unwrap_or(false);
    s.at.load(Ordering::Relaxed) * 4
        + s.playing.load(Ordering::Relaxed) as i64
        + if changed { 2 } else { 0 }
}
/// Look for keyboards and speakers that came or went.
#[unsafe(no_mangle)]
pub extern "system" fn Java_descant_Native_scan(_env: EnvUnowned, _this: JObject) {
    let _ = catch_unwind(AssertUnwindSafe(|| studio().scan()));
}
/// Android gives out its speakers and keyboards only to a program that says which app it is.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_descant_Native_attach<'a>(
    mut env: EnvUnowned<'a>,
    _this: JObject<'a>,
    app: JObject<'a>,
) {
    env.with_env(|env: &mut Env| -> Out<()> {
        static ONCE: OnceLock<()> = OnceLock::new();
        let vm = env.get_java_vm()?.get_raw();
        let app = env.new_global_ref(&app)?;
        ONCE.get_or_init(|| {
            // SAFETY: both pointers stay valid for the life of the process: there is one machine, and the
            // global reference to the application is never released.
            unsafe { ndk_context::initialize_android_context(vm.cast(), app.as_raw().cast()) };
            std::mem::forget(app);
        });
        Ok(())
    })
    .resolve::<Throw>()
}
