//! What the phone itself does: the Back button, phone calls, notifications, today's date.
use crate::{App, Route};
use dioxus::prelude::*;

/// Seconds since 1970.
#[cfg(not(target_arch = "wasm32"))]
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
#[cfg(target_arch = "wasm32")]
pub fn now() -> u64 {
    (js_sys::Date::now() / 1000.0) as u64
}
/// Days since 1970, to see whether a day has passed.
pub fn day() -> u64 {
    now() / 86_400
}

pub async fn sleep(seconds: u32) {
    #[cfg(not(target_arch = "wasm32"))]
    tokio::time::sleep(std::time::Duration::from_secs(seconds.into())).await;
    #[cfg(target_arch = "wasm32")]
    gloo_timers::future::TimeoutFuture::new(seconds * 1000).await;
}

/// Android's Back button walks through the web view's own history, but the app's pages live in Rust. So every page
/// change is noted there too, and "one back" from the phone becomes "one back" in the app. On the first page Back closes the app.
/// (The two short lines of script are the only way to reach that history.)
#[cfg(not(target_arch = "wasm32"))]
pub fn use_back_button(app: App, route: &Route) {
    let route = route.clone();
    let mut back = app.back;
    let mut sheet = app.sheet;
    let mut last = use_hook(|| CopyValue::new(route.clone()));
    use_future(move || async move {
        let mut pressed = document::eval("window.addEventListener('popstate', () => dioxus.send(true)); await new Promise(() => {});");
        while pressed.recv::<bool>().await.is_ok() {
            if *sheet.peek() {
                // Only the filter panel closes. The page stays, so the phone gets its history step back.
                sheet.set(false);
                document::eval("history.pushState(1, '');");
                continue;
            }
            back.set(true);
            navigator().go_back();
        }
    });
    use_effect(use_reactive!(|route| {
        if *last.peek() != route {
            last.set(route);
            if !*back.peek() {
                document::eval("history.pushState(1, '');");
            }
        }
        if *back.peek() {
            back.set(false);
        }
    }));
}
#[cfg(target_arch = "wasm32")]
pub fn use_back_button(_: App, _: &Route) {}

/// One step back: from the arrow at the top or a swipe from the edge.
#[cfg(not(target_arch = "wasm32"))]
pub fn go_back(_: App) {
    document::eval("history.back();");
}
#[cfg(target_arch = "wasm32")]
pub fn go_back(mut app: App) {
    if *app.sheet.peek() { app.sheet.set(false) } else { navigator().go_back() }
}

/// What only Android itself can do. Every call goes through `ask`: when something fails, the app carries on without it.
#[cfg(target_os = "android")]
mod android {
    use jni::{JNIEnv, JavaVM, errors::Result, objects::{JObject, JString}};
    use pcp_core::notices::{Notice, Notices};
    use std::{sync::atomic::{AtomicBool, Ordering::Relaxed}, time::Duration};

    const CHANNEL: &str = "news";
    /// The app is on the screen.
    static OPEN: AtomicBool = AtomicBool::new(false);
    pub fn set_open(open: bool) {
        OPEN.store(open, Relaxed);
    }

    fn ask<T>(f: impl FnOnce(&mut JNIEnv, &JObject) -> Result<T>) -> Option<T> {
        let ctx = ndk_context::android_context();
        // SAFETY: both pointers come from the running Android activity, which outlives this call.
        let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }.ok()?;
        let activity = unsafe { JObject::from_raw(ctx.context().cast()) };
        let mut env = vm.attach_current_thread().ok()?;
        let r = f(&mut env, &activity);
        if r.is_err() {
            let _ = env.exception_clear();
        }
        r.ok()
    }
    fn open(env: &mut JNIEnv, activity: &JObject, intent: &JObject) -> Result<()> {
        env.call_method(intent, "addFlags", "(I)Landroid/content/Intent;", &[0x1000_0000.into()])?;
        env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[intent.into()])?;
        Ok(())
    }
    fn service<'a>(env: &mut JNIEnv<'a>, context: &JObject, name: &str) -> Result<JObject<'a>> {
        let name = env.new_string(name)?;
        env.call_method(context, "getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;", &[(&name).into()])?.l()
    }

    /// Opens the phone's dialler with the shop's number; the customer presses call.
    pub fn call(number: &str) {
        ask(|env, activity| {
            let uri = env.new_string(format!("tel:{number}"))?;
            let uri = env.call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[(&uri).into()])?.l()?;
            let action = env.new_string("android.intent.action.DIAL")?;
            let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;Landroid/net/Uri;)V", &[(&action).into(), (&uri).into()])?;
            open(env, activity, &intent)
        });
    }

    /// Tells Android to wake `NewsCheck` (android/NewsCheck.kt) about every 15 minutes, the most it allows, also after
    /// the phone was restarted.
    pub fn start_background_check() {
        OPEN.store(true, Relaxed);
        ask(|env, activity| {
            // The channel: how these notifications are named in the phone's settings. 4 = also shown at the top.
            let (id, name) = (env.new_string(CHANNEL)?, env.new_string("Orders and shop news")?);
            let channel = env.new_object("android/app/NotificationChannel", "(Ljava/lang/String;Ljava/lang/CharSequence;I)V", &[(&id).into(), (&name).into(), 4.into()])?;
            let manager = service(env, activity, "notification")?;
            env.call_method(&manager, "createNotificationChannel", "(Landroid/app/NotificationChannel;)V", &[(&channel).into()])?;

            let jobs = service(env, activity, "jobscheduler")?;
            if !env.call_method(&jobs, "getPendingJob", "(I)Landroid/app/job/JobInfo;", &[1.into()])?.l()?.is_null() {
                return Ok(());
            }
            let class = env.new_string("com.pcparadisebd.app.NewsCheck")?;
            let class = env.new_object("android/content/ComponentName", "(Landroid/content/Context;Ljava/lang/String;)V", &[activity.into(), (&class).into()])?;
            let job = env.new_object("android/app/job/JobInfo$Builder", "(ILandroid/content/ComponentName;)V", &[1.into(), (&class).into()])?;
            const BUILDER: &str = "Landroid/app/job/JobInfo$Builder;";
            env.call_method(&job, "setPeriodic", format!("(J){BUILDER}"), &[(15 * 60 * 1000i64).into()])?;
            env.call_method(&job, "setRequiredNetworkType", format!("(I){BUILDER}"), &[1.into()])?; // any internet
            env.call_method(&job, "setPersisted", format!("(Z){BUILDER}"), &[true.into()])?;
            let job = env.call_method(&job, "build", "()Landroid/app/job/JobInfo;", &[])?.l()?;
            env.call_method(&jobs, "schedule", "(Landroid/app/job/JobInfo;)I", &[(&job).into()])?;
            Ok(())
        });
    }
    /// One more look before Android's next round, while an order is on its way.
    fn check_again(env: &mut JNIEnv, context: &JObject) -> Result<()> {
        let news: Notices = crate::api().store().get("notices").unwrap_or_default();
        news.next_check().map_or(Ok(()), |seconds| check_in(env, context, 2, seconds))
    }
    /// One look after so many seconds. `id`: a new one replaces the one with the same number.
    fn check_in(env: &mut JNIEnv, context: &JObject, id: i32, seconds: i64) -> Result<()> {
        let class = env.new_string("com.pcparadisebd.app.NewsCheck")?;
        let class = env.new_object("android/content/ComponentName", "(Landroid/content/Context;Ljava/lang/String;)V", &[context.into(), (&class).into()])?;
        let job = env.new_object("android/app/job/JobInfo$Builder", "(ILandroid/content/ComponentName;)V", &[id.into(), (&class).into()])?;
        const BUILDER: &str = "Landroid/app/job/JobInfo$Builder;";
        env.call_method(&job, "setMinimumLatency", format!("(J){BUILDER}"), &[(seconds * 1000).into()])?;
        env.call_method(&job, "setRequiredNetworkType", format!("(I){BUILDER}"), &[1.into()])?;
        let job = env.call_method(&job, "build", "()Landroid/app/job/JobInfo;", &[])?.l()?;
        let jobs = service(env, context, "jobscheduler")?;
        env.call_method(&jobs, "schedule", "(Landroid/app/job/JobInfo;)I", &[(&job).into()])?;
        Ok(())
    }
    /// The customer left the app: from now on the background check looks for news.
    pub fn app_left() {
        set_open(false);
        crate::api().store().set("left-at", &super::now());
        ask(|env, activity| check_again(env, activity));
    }
    /// A test: goes the same way as real news, through Android's own waking up of the app.
    pub fn test_notification() {
        crate::api().store().set("test", &true);
        ask(|env, activity| check_in(env, activity, 3, 10));
    }
    /// The phone's page about this app, with its battery and background settings.
    pub fn app_settings() {
        ask(|env, activity| {
            let name = env.call_method(activity, "getPackageName", "()Ljava/lang/String;", &[])?.l()?;
            let name: String = env.get_string(&name.into())?.into();
            let uri = env.new_string(format!("package:{name}"))?;
            let uri = env.call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[(&uri).into()])?.l()?;
            let action = env.new_string("android.settings.APPLICATION_DETAILS_SETTINGS")?;
            let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;Landroid/net/Uri;)V", &[(&action).into(), (&uri).into()])?;
            open(env, activity, &intent)
        });
    }
    /// Shows it as a notification of the phone, also on the home screen and the lock screen. False = not allowed.
    pub fn show_notification(n: &Notice) -> bool {
        ask(|env, activity| {
            let on = allowed(env, activity)?;
            if on {
                show(env, activity, n)?;
            }
            Ok(on)
        })
        .unwrap_or(false)
    }
    /// The customer looks at the list in the app: the same ones needn't stay on the phone.
    pub fn clear_notifications() {
        ask(|env, activity| {
            let manager = service(env, activity, "notification")?;
            env.call_method(&manager, "cancelAll", "()V", &[])?;
            Ok(())
        });
    }
    pub fn app_is_open() -> bool {
        OPEN.load(Relaxed)
    }

    /// Called by android/NewsCheck.kt, on a thread of its own, also when the app itself isn't running.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_pcparadisebd_app_NewsCheck_check(mut env: JNIEnv, context: JObject) {
        // Noted for the Notifications page: this phone lets the app look while it is closed.
        let store = crate::api().store().clone();
        store.set("checked-at", &super::now());
        if store.get::<bool>("test").is_some() {
            store.remove("test");
            let test = Notice { key: "test".into(), title: "It works".into(), text: "PC PARADISE can send you notifications while the app is closed.".into(), to: "/notifications".into(), ..Default::default() };
            if show(&mut env, &context, &test).is_err() {
                let _ = env.exception_clear();
            }
        }
        // The open app looks for news itself. Without permission there is nothing to show.
        if app_is_open() || !allowed(&mut env, &context).unwrap_or(false) {
            let _ = env.exception_clear();
            return;
        }
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
        let look = async { tokio::time::timeout(Duration::from_secs(120), crate::api().background_news(super::now())).await };
        for n in runtime.block_on(look).unwrap_or_default().iter().take(3) {
            if show(&mut env, &context, n).is_err() {
                let _ = env.exception_clear();
            }
        }
        // Last, because Android ends this look when the next one is planned.
        if check_again(&mut env, &context).is_err() {
            let _ = env.exception_clear();
        }
    }

    fn show(env: &mut JNIEnv, context: &JObject, n: &Notice) -> Result<()> {
        // A tap opens the app at the page the notification is about.
        let package = env.call_method(context, "getPackageName", "()Ljava/lang/String;", &[])?.l()?;
        let packages = env.call_method(context, "getPackageManager", "()Landroid/content/pm/PackageManager;", &[])?.l()?;
        let intent = env.call_method(&packages, "getLaunchIntentForPackage", "(Ljava/lang/String;)Landroid/content/Intent;", &[(&package).into()])?.l()?;
        let (key, page) = (env.new_string("page")?, env.new_string(&n.to)?);
        env.call_method(&intent, "putExtra", "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;", &[(&key).into(), (&page).into()])?;
        let id = n.key.bytes().fold(7i32, |h, b| h.wrapping_mul(31).wrapping_add(b.into()));
        // 0x0c000000 = FLAG_UPDATE_CURRENT and FLAG_IMMUTABLE
        let tap = env.call_static_method("android/app/PendingIntent", "getActivity", "(Landroid/content/Context;ILandroid/content/Intent;I)Landroid/app/PendingIntent;", &[context.into(), id.into(), (&intent).into(), 0x0c00_0000.into()])?.l()?;

        let resources = env.call_method(context, "getResources", "()Landroid/content/res/Resources;", &[])?.l()?;
        let (name, kind) = (env.new_string("notification")?, env.new_string("drawable")?);
        let icon = env.call_method(&resources, "getIdentifier", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I", &[(&name).into(), (&kind).into(), (&package).into()])?.i()?;

        const BUILDER: &str = "Landroid/app/Notification$Builder;";
        let channel = env.new_string(CHANNEL)?;
        let b = env.new_object("android/app/Notification$Builder", "(Landroid/content/Context;Ljava/lang/String;)V", &[context.into(), (&channel).into()])?;
        let (title, text) = (env.new_string(&n.title)?, env.new_string(&n.text)?);
        env.call_method(&b, "setSmallIcon", format!("(I){BUILDER}"), &[icon.into()])?;
        env.call_method(&b, "setColor", format!("(I){BUILDER}"), &[(0xffcd_0124u32 as i32).into()])?;
        env.call_method(&b, "setContentTitle", format!("(Ljava/lang/CharSequence;){BUILDER}"), &[(&title).into()])?;
        env.call_method(&b, "setContentText", format!("(Ljava/lang/CharSequence;){BUILDER}"), &[(&text).into()])?;
        // Long texts open up to more than one line.
        let long = env.new_object("android/app/Notification$BigTextStyle", "()V", &[])?;
        env.call_method(&long, "bigText", "(Ljava/lang/CharSequence;)Landroid/app/Notification$BigTextStyle;", &[(&text).into()])?;
        env.call_method(&b, "setStyle", format!("(Landroid/app/Notification$Style;){BUILDER}"), &[(&long).into()])?;
        env.call_method(&b, "setAutoCancel", format!("(Z){BUILDER}"), &[true.into()])?;
        env.call_method(&b, "setContentIntent", format!("(Landroid/app/PendingIntent;){BUILDER}"), &[(&tap).into()])?;
        let done = env.call_method(&b, "build", "()Landroid/app/Notification;", &[])?.l()?;
        let manager = service(env, context, "notification")?;
        env.call_method(&manager, "notify", "(ILandroid/app/Notification;)V", &[id.into(), (&done).into()])?;
        Ok(())
    }

    fn allowed(env: &mut JNIEnv, context: &JObject) -> Result<bool> {
        let manager = service(env, context, "notification")?;
        env.call_method(&manager, "areNotificationsEnabled", "()Z", &[])?.z()
    }
    pub fn notifications_on() -> bool {
        ask(|env, activity| allowed(env, activity)).unwrap_or(false)
    }

    /// Android's own question "Allow PC PARADISE to send you notifications?" (Android 13 and newer; older ones allow it).
    pub fn ask_notifications() {
        if notifications_on() {
            return;
        }
        ask(|env, activity| {
            if env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?.i()? >= 33 {
                let permission = env.new_string("android.permission.POST_NOTIFICATIONS")?;
                let list = env.new_object_array(1, "java/lang/String", &permission)?;
                env.call_method(activity, "requestPermissions", "([Ljava/lang/String;I)V", &[(&list).into(), 7.into()])?;
            }
            Ok(())
        });
    }

    /// The phone's settings page for this app's notifications.
    pub fn notification_settings() {
        ask(|env, activity| {
            let action = env.new_string("android.settings.APP_NOTIFICATION_SETTINGS")?;
            let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[(&action).into()])?;
            let key = env.new_string("android.provider.extra.APP_PACKAGE")?;
            let name = env.call_method(activity, "getPackageName", "()Ljava/lang/String;", &[])?.l()?;
            env.call_method(&intent, "putExtra", "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;", &[(&key).into(), (&name).into()])?;
            open(env, activity, &intent)
        });
    }

    /// The page a tapped notification is about, when it started the app. Only once.
    pub fn opened_page() -> Option<String> {
        ask(|env, activity| {
            let intent = env.call_method(activity, "getIntent", "()Landroid/content/Intent;", &[])?.l()?;
            // Opened again from the list of recent apps: Android repeats the old tap. That is no news.
            if env.call_method(&intent, "getFlags", "()I", &[])?.i()? & 0x0010_0000 != 0 {
                return Ok(None);
            }
            let key = env.new_string("page")?;
            let page: JString = env.call_method(&intent, "getStringExtra", "(Ljava/lang/String;)Ljava/lang/String;", &[(&key).into()])?.l()?.into();
            if page.is_null() {
                return Ok(None);
            }
            env.call_method(&intent, "removeExtra", "(Ljava/lang/String;)V", &[(&key).into()])?;
            Ok(Some(env.get_string(&page)?.into()))
        })?
    }
}
#[cfg(target_os = "android")]
pub use android::*;

/// Counts how often the customer came back to the app.
#[cfg(target_os = "android")]
pub fn use_coming_back(mut times: Signal<u32>) {
    use dioxus::mobile::{tao::event::Event, use_wry_event_handler};
    use_wry_event_handler(move |e, _| {
        match e {
            Event::Resumed => {
                set_open(true);
                times += 1;
            }
            Event::Suspended => app_left(),
            _ => {}
        }
    });
}

// In the browser on the PC (only for testing the screens) none of this exists.
#[cfg(not(target_os = "android"))]
mod elsewhere {
    pub fn call(_number: &str) {}
    pub fn start_background_check() {}
    pub fn clear_notifications() {}
    pub fn show_notification(_: &pcp_core::notices::Notice) -> bool {
        false
    }
    pub fn app_is_open() -> bool {
        true
    }
    pub fn notifications_on() -> bool {
        true
    }
    pub fn ask_notifications() {}
    pub fn test_notification() {}
    pub fn app_settings() {}
    pub fn notification_settings() {}
    pub fn opened_page() -> Option<String> {
        None
    }
    pub fn use_coming_back(_: dioxus::prelude::Signal<u32>) {}
}
#[cfg(not(target_os = "android"))]
pub use elsewhere::*;
