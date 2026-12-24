use crate::engine::ScheduledNotification;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};
use std::task::{Context, Poll, Waker};

/// Raw result from the offline ML Kit produce/package identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentifyRaw {
    pub labels_csv: String,
    pub ocr_text: String,
}

/// Outcome delivered when the native barcode camera finishes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BarcodeScanEvent {
    Found(String),
    Cancelled,
}

/// One-shot async waiter backed by a Mutex + Waker.
/// Works on ANY async executor (no Tokio reactor required).
struct EventSlot<T> {
    value: Option<T>,
    waker: Option<Waker>,
}

struct SharedSlot<T> {
    lock: Mutex<EventSlot<T>>,
}

impl<T> SharedSlot<T> {
    fn new() -> Self {
        Self {
            lock: Mutex::new(EventSlot {
                value: None,
                waker: None,
            }),
        }
    }

    fn reset(&self) {
        if let Ok(mut g) = self.lock.lock() {
            g.value = None;
            g.waker = None;
        }
    }

    fn send(&self, val: T) {
        if let Ok(mut g) = self.lock.lock() {
            g.value = Some(val);
            if let Some(w) = g.waker.take() {
                w.wake();
            }
        }
    }

    fn poll_take(&self, cx: &mut Context<'_>) -> Poll<T> {
        let Ok(mut g) = self.lock.lock() else {
            return Poll::Pending;
        };
        if let Some(v) = g.value.take() {
            Poll::Ready(v)
        } else {
            g.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

struct SlotFuture<T: 'static>(&'static SharedSlot<T>);

impl<T: 'static> Future for SlotFuture<T> {
    type Output = T;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        self.0.poll_take(cx)
    }
}

fn barcode_slot() -> &'static SharedSlot<BarcodeScanEvent> {
    static SLOT: OnceLock<SharedSlot<BarcodeScanEvent>> = OnceLock::new();
    SLOT.get_or_init(SharedSlot::new)
}

fn identify_slot() -> &'static SharedSlot<Option<IdentifyRaw>> {
    static SLOT: OnceLock<SharedSlot<Option<IdentifyRaw>>> = OnceLock::new();
    SLOT.get_or_init(SharedSlot::new)
}

fn date_slot() -> &'static SharedSlot<Option<String>> {
    static SLOT: OnceLock<SharedSlot<Option<String>>> = OnceLock::new();
    SLOT.get_or_init(SharedSlot::new)
}

/// Runs a Tokio-dependent future (like `reqwest`) on a dedicated lazy Tokio runtime
/// and wakes the calling Dioxus `spawn` task when complete.
pub fn run_on_tokio<F, T>(fut: F) -> impl Future<Output = T> + Send + 'static
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let slot = Arc::new(SharedSlot::<T>::new());
    let slot_bg = slot.clone();
    std::thread::spawn(move || {
        let rt = tokio_runtime();
        let out = rt.block_on(fut);
        slot_bg.send(out);
    });

    struct ArcSlotFuture<T>(Arc<SharedSlot<T>>);
    impl<T> Future for ArcSlotFuture<T> {
        type Output = T;
        fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
            self.0.poll_take(cx)
        }
    }
    ArcSlotFuture(slot)
}

fn tokio_runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("failed to build background tokio runtime")
    })
}

/// Resolves the best writable SQLite database path per target OS.
pub fn resolve_database_path() -> PathBuf {
    #[cfg(target_os = "android")]
    {
        if let Some(dir) = dioxus_native::current_android_app().internal_data_path() {
            return dir.join("crisper.db");
        }
    }

    if let Some(proj) = directories::ProjectDirs::from("app", "Crisper", "Crisper") {
        return proj.data_local_dir().join("crisper.db");
    }

    PathBuf::from("crisper.db")
}

/// Returns (top_dp, bottom_dp) safe-area insets so UI never overlaps the clock or gesture bar.
/// Also triggers one-time JNI native callback registration at startup.
pub fn safe_area_insets_dp() -> (i32, i32) {
    #[cfg(target_os = "android")]
    {
        return android_jni::get_safe_area_insets_dp().unwrap_or((36, 20));
    }
    #[cfg(not(target_os = "android"))]
    {
        (0, 0)
    }
}

/// Launches the native live camera barcode scanner on Android.
pub fn start_live_barcode_scan() -> bool {
    barcode_slot().reset();
    #[cfg(target_os = "android")]
    {
        return android_jni::start_barcode_scan().is_ok();
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

/// Awaits the result of the active native barcode scan (zero polling, no Tokio required).
pub fn wait_for_barcode_scan() -> impl Future<Output = BarcodeScanEvent> + Send + 'static {
    SlotFuture(barcode_slot())
}

/// Opens Android's native numeric-only date keypad dialog.
pub fn open_numeric_date_picker(initial_iso: &str) -> bool {
    date_slot().reset();
    #[cfg(target_os = "android")]
    {
        return android_jni::open_numeric_date_picker(initial_iso).is_ok();
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = initial_iso;
        false
    }
}

/// Launches single-shot offline produce / 404 package identification (ML Kit labels + OCR).
pub fn start_identify_scan() -> bool {
    identify_slot().reset();
    #[cfg(target_os = "android")]
    {
        return android_jni::start_identify_scan().is_ok();
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

/// Awaits the result of `start_identify_scan()` (`None` if cancelled).
pub fn wait_for_identify_scan() -> impl Future<Output = Option<IdentifyRaw>> + Send + 'static {
    SlotFuture(identify_slot())
}

/// Launches the unified Quick Scan session (barcode -> background lookup -> expiry date OCR).
pub fn start_quick_scan() -> bool {
    barcode_slot().reset();
    date_slot().reset();
    #[cfg(target_os = "android")]
    {
        return android_jni::start_quick_scan().is_ok();
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

/// Launches the native live camera expiration date scanner (ML Kit OCR -> Rust parser).
pub fn start_expiry_date_scan() -> bool {
    date_slot().reset();
    #[cfg(target_os = "android")]
    {
        return android_jni::start_expiry_date_scan().is_ok();
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

/// Awaits the result of the active numeric date picker (`None` if cancelled).
pub fn wait_for_picked_date() -> impl Future<Output = Option<String>> + Send + 'static {
    SlotFuture(date_slot())
}

/// Performs an HTTP GET using Android's native TLS stack on Android.
pub fn http_get_text(url: &str) -> Result<Option<String>, String> {
    #[cfg(target_os = "android")]
    {
        return android_jni::http_get_text(url);
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = url;
        Err("use reqwest on non-Android".to_string())
    }
}

pub fn is_android() -> bool {
    cfg!(target_os = "android")
}

/// Platform notification sync contract.
pub fn sync_os_notifications(plan: &[ScheduledNotification]) -> Result<usize, String> {
    Ok(plan.len())
}

pub fn platform_label() -> &'static str {
    #[cfg(target_os = "android")]
    {
        "Android · Dioxus Native (WGPU)"
    }
    #[cfg(target_os = "ios")]
    {
        "iOS · Dioxus Native (Metal/WGPU)"
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        "Desktop · Dioxus Native (WGPU)"
    }
}

#[cfg(target_os = "android")]
mod android_jni {
    use super::{BarcodeScanEvent, IdentifyRaw, barcode_slot, date_slot, identify_slot};
    use crate::input::decode_barcode_from_image;
    use image::{DynamicImage, GrayImage};
    use jni::JNIEnv;
    use jni::JavaVM;
    use jni::NativeMethod;
    use jni::objects::{JByteArray, JObject, JString, JValue};
    use jni::sys::{jint, jstring};
    use std::ffi::c_void;
    use std::sync::OnceLock;

    fn ensure_natives_registered(
        env: &mut JNIEnv<'_>,
        activity: &JObject<'_>,
    ) -> Result<(), String> {
        static REGISTERED: OnceLock<Result<(), String>> = OnceLock::new();
        REGISTERED
            .get_or_init(|| {
                let class = env
                    .get_object_class(activity)
                    .map_err(|e| format!("get_object_class: {e}"))?;
                let methods = [
                    NativeMethod {
                        name: "decodeLumaFrame".into(),
                        sig: "([BII)Ljava/lang/String;".into(),
                        fn_ptr: native_decode_luma_frame as *const () as *mut c_void,
                    },
                    NativeMethod {
                        name: "onBarcodeResult".into(),
                        sig: "(Ljava/lang/String;)V".into(),
                        fn_ptr: native_on_barcode_result as *const () as *mut c_void,
                    },
                    NativeMethod {
                        name: "onBarcodeCancelled".into(),
                        sig: "()V".into(),
                        fn_ptr: native_on_barcode_cancelled as *const () as *mut c_void,
                    },
                    NativeMethod {
                        name: "onDatePicked".into(),
                        sig: "(Ljava/lang/String;)V".into(),
                        fn_ptr: native_on_date_picked as *const () as *mut c_void,
                    },
                    NativeMethod {
                        name: "onDatePickerCancelled".into(),
                        sig: "()V".into(),
                        fn_ptr: native_on_date_picker_cancelled as *const () as *mut c_void,
                    },
                    NativeMethod {
                        name: "parseExpiryDate".into(),
                        sig: "(Ljava/lang/String;)Ljava/lang/String;".into(),
                        fn_ptr: native_parse_expiry_date as *const () as *mut c_void,
                    },
                    NativeMethod {
                        name: "onIdentifyResult".into(),
                        sig: "(Ljava/lang/String;Ljava/lang/String;)V".into(),
                        fn_ptr: native_on_identify_result as *const () as *mut c_void,
                    },
                    NativeMethod {
                        name: "onIdentifyCancelled".into(),
                        sig: "()V".into(),
                        fn_ptr: native_on_identify_cancelled as *const () as *mut c_void,
                    },
                ];
                env.register_native_methods(class, &methods)
                    .map_err(|e| format!("register_native_methods: {e}"))
            })
            .clone()
    }

    fn with_activity<R>(
        f: impl FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> Result<R, String>,
    ) -> Result<R, String> {
        let app = dioxus_native::current_android_app();
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }
            .map_err(|e| format!("JavaVM error: {e}"))?;
        let mut env = vm
            .attach_current_thread()
            .map_err(|e| format!("JNI attach error: {e}"))?;
        let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };

        if let Err(err) = ensure_natives_registered(&mut env, &activity) {
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_describe();
                let _ = env.exception_clear();
            }
            return Err(err);
        }

        let res = f(&mut env, &activity);
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
            return Err("Java exception during JNI call".to_string());
        }
        res
    }

    pub fn get_safe_area_insets_dp() -> Result<(i32, i32), String> {
        with_activity(|env, activity| {
            let top = env
                .call_method(activity, "getTopInsetDp", "()I", &[])
                .map_err(|e| e.to_string())?
                .i()
                .map_err(|e| e.to_string())?;
            let bottom = env
                .call_method(activity, "getBottomInsetDp", "()I", &[])
                .map_err(|e| e.to_string())?
                .i()
                .map_err(|e| e.to_string())?;
            Ok((top.max(0), bottom.max(0)))
        })
    }

    pub fn start_barcode_scan() -> Result<(), String> {
        with_activity(|env, activity| {
            env.call_method(activity, "startBarcodeScan", "()V", &[])
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn start_identify_scan() -> Result<(), String> {
        with_activity(|env, activity| {
            env.call_method(activity, "startIdentifyScan", "()V", &[])
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn start_quick_scan() -> Result<(), String> {
        with_activity(|env, activity| {
            env.call_method(activity, "startQuickScan", "()V", &[])
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn start_expiry_date_scan() -> Result<(), String> {
        with_activity(|env, activity| {
            env.call_method(activity, "startExpiryDateScan", "()V", &[])
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn open_numeric_date_picker(initial_iso: &str) -> Result<(), String> {
        with_activity(|env, activity| {
            let j_initial = env.new_string(initial_iso).map_err(|e| e.to_string())?;
            let obj: JObject<'_> = j_initial.into();
            env.call_method(
                activity,
                "openNumericDatePicker",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&obj)],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn http_get_text(url: &str) -> Result<Option<String>, String> {
        with_activity(|env, activity| {
            let j_url = env.new_string(url).map_err(|e| e.to_string())?;
            let url_obj: JObject<'_> = j_url.into();
            let result = env
                .call_method(
                    activity,
                    "httpGet",
                    "(Ljava/lang/String;)Ljava/lang/String;",
                    &[JValue::Object(&url_obj)],
                )
                .map_err(|e| e.to_string())?
                .l()
                .map_err(|e| e.to_string())?;
            if result.is_null() {
                return Ok(None);
            }
            let jstr: JString<'_> = result.into();
            let text: String = env.get_string(&jstr).map_err(|e| e.to_string())?.into();
            Ok(Some(text))
        })
    }

    // --- Native callbacks registered explicitly via register_native_methods ---

    extern "system" fn native_decode_luma_frame<'local>(
        env: JNIEnv<'local>,
        _this: JObject<'local>,
        y_bytes: JByteArray<'local>,
        width: jint,
        height: jint,
    ) -> jstring {
        if width <= 0 || height <= 0 {
            return std::ptr::null_mut();
        }
        let Ok(bytes) = env.convert_byte_array(y_bytes) else {
            return std::ptr::null_mut();
        };
        let Some(gray) = GrayImage::from_raw(width as u32, height as u32, bytes) else {
            return std::ptr::null_mut();
        };
        let img = DynamicImage::ImageLuma8(gray);
        match decode_barcode_from_image(&img) {
            Some(decoded) => env
                .new_string(decoded.code)
                .map(|s| s.into_raw())
                .unwrap_or(std::ptr::null_mut()),
            None => std::ptr::null_mut(),
        }
    }

    extern "system" fn native_on_barcode_result<'local>(
        mut env: JNIEnv<'local>,
        _this: JObject<'local>,
        code: JString<'local>,
    ) {
        if let Ok(java_str) = env.get_string(&code) {
            let s: String = java_str.into();
            barcode_slot().send(BarcodeScanEvent::Found(s));
        } else {
            barcode_slot().send(BarcodeScanEvent::Cancelled);
        }
    }

    extern "system" fn native_on_barcode_cancelled<'local>(
        _env: JNIEnv<'local>,
        _this: JObject<'local>,
    ) {
        barcode_slot().send(BarcodeScanEvent::Cancelled);
    }

    extern "system" fn native_on_date_picked<'local>(
        mut env: JNIEnv<'local>,
        _this: JObject<'local>,
        date_iso: JString<'local>,
    ) {
        if let Ok(java_str) = env.get_string(&date_iso) {
            let s: String = java_str.into();
            date_slot().send(Some(s));
        } else {
            date_slot().send(None);
        }
    }

    extern "system" fn native_parse_expiry_date<'local>(
        mut env: JNIEnv<'local>,
        _this: JObject<'local>,
        raw_text: JString<'local>,
    ) -> jstring {
        let Ok(java_str) = env.get_string(&raw_text) else {
            return std::ptr::null_mut();
        };
        let text: String = java_str.into();
        let today = chrono::Local::now().date_naive();
        match crate::input::parse_expiry_date(&text, today) {
            Some(date) => env
                .new_string(date.format("%Y-%m-%d").to_string())
                .map(|s| s.into_raw())
                .unwrap_or(std::ptr::null_mut()),
            None => std::ptr::null_mut(),
        }
    }

    extern "system" fn native_on_identify_result<'local>(
        mut env: JNIEnv<'local>,
        _this: JObject<'local>,
        labels_csv: JString<'local>,
        ocr_text: JString<'local>,
    ) {
        let labels = env
            .get_string(&labels_csv)
            .map(|s| -> String { s.into() })
            .unwrap_or_default();
        let ocr = env
            .get_string(&ocr_text)
            .map(|s| -> String { s.into() })
            .unwrap_or_default();
        identify_slot().send(Some(IdentifyRaw {
            labels_csv: labels,
            ocr_text: ocr,
        }));
    }

    extern "system" fn native_on_identify_cancelled<'local>(
        _env: JNIEnv<'local>,
        _this: JObject<'local>,
    ) {
        identify_slot().send(None);
    }

    extern "system" fn native_on_date_picker_cancelled<'local>(
        _env: JNIEnv<'local>,
        _this: JObject<'local>,
    ) {
        date_slot().send(None);
    }
}
