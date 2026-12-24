package dev.dioxus.main

import android.Manifest
import android.annotation.SuppressLint
import android.app.AlertDialog
import android.app.Dialog
import android.app.NativeActivity
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.ImageFormat
import android.graphics.SurfaceTexture
import android.graphics.drawable.GradientDrawable
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.media.ImageReader
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.text.Editable
import android.text.InputFilter
import android.text.InputType
import android.text.TextWatcher
import android.util.Log
import android.util.Size
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import android.view.Surface
import android.view.TextureView
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.label.ImageLabeler
import com.google.mlkit.vision.label.ImageLabeling
import com.google.mlkit.vision.label.defaults.ImageLabelerOptions
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.TextRecognizer
import com.google.mlkit.vision.text.latin.TextRecognizerOptions
import java.time.LocalDate
import java.util.Locale
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

class MainActivity : NativeActivity() {

    private external fun decodeLumaFrame(yBytes: ByteArray, width: Int, height: Int): String?
    private external fun onBarcodeResult(code: String)
    private external fun onBarcodeCancelled()
    private external fun onDatePicked(dateIso: String)
    private external fun onDatePickerCancelled()
    private external fun parseExpiryDate(rawText: String): String?
    private external fun onIdentifyResult(labelsCsv: String, ocrText: String)
    private external fun onIdentifyCancelled()

    private enum class ScanMode { BARCODE, EXPIRY_DATE, QUICK_SCAN, IDENTIFY }

    @Volatile
    private var activeScanMode: ScanMode = ScanMode.BARCODE
    @Volatile
    private var isQuickScanSession: Boolean = false
    private var pendingScanMode: ScanMode = ScanMode.BARCODE
    private val quickBarcodePhaseDone = AtomicBoolean(false)
    private val captureIdentifyRequested = AtomicBoolean(false)

    private var scannerDialog: Dialog? = null
    private var hintLabel: TextView? = null
    private var guideView: View? = null
    private var skipButton: Button? = null
    private var cameraDevice: CameraDevice? = null
    private var captureSession: CameraCaptureSession? = null
    private var imageReader: ImageReader? = null
    private var cameraThread: HandlerThread? = null
    private var cameraHandler: Handler? = null
    private var textRecognizer: TextRecognizer? = null
    private var imageLabeler: ImageLabeler? = null

    private val scanFinished = AtomicBoolean(false)
    private val decodeInFlight = AtomicBoolean(false)
    private var lastDecodeMs: Long = 0L
    private var lastOcrCandidate: String? = null
    private var lastOcrStreak: Int = 0

    companion object {
        private const val TAG = "Crisper"
        private const val REQ_CAMERA = 4101
    }

    private inline fun safeCall(label: String, block: () -> Unit) {
        try {
            block()
        } catch (t: Throwable) {
            Log.e(TAG, "Error in $label", t)
        }
    }

    // --- Safe-area insets (in dp) for CSS padding ---

    fun getTopInsetDp(): Int {
        return try {
            val density = resources.displayMetrics.density.coerceAtLeast(1f)
            val px = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                window.decorView.rootWindowInsets
                    ?.getInsets(
                        android.view.WindowInsets.Type.statusBars() or
                            android.view.WindowInsets.Type.displayCutout()
                    )?.top ?: 0
            } else {
                0
            }
            val finalPx = if (px > 0) px else dimenPx("status_bar_height")
            (finalPx / density).toInt()
        } catch (t: Throwable) {
            Log.e(TAG, "getTopInsetDp failed", t)
            32
        }
    }

    fun getBottomInsetDp(): Int {
        return try {
            val density = resources.displayMetrics.density.coerceAtLeast(1f)
            val px = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                window.decorView.rootWindowInsets
                    ?.getInsets(android.view.WindowInsets.Type.navigationBars())
                    ?.bottom ?: 0
            } else {
                0
            }
            val finalPx = if (px > 0) px else dimenPx("navigation_bar_height")
            (finalPx / density).toInt()
        } catch (t: Throwable) {
            Log.e(TAG, "getBottomInsetDp failed", t)
            20
        }
    }

    fun httpGet(urlStr: String): String? {
        var conn: java.net.HttpURLConnection? = null
        return try {
            val url = java.net.URL(urlStr)
            conn = (url.openConnection() as java.net.HttpURLConnection).apply {
                requestMethod = "GET"
                connectTimeout = 5000
                readTimeout = 5000
                instanceFollowRedirects = true
                setRequestProperty("User-Agent", "CrisperFridgeApp/0.1 (Dioxus Native Android)")
                setRequestProperty("Accept", "application/json")
            }
            val code = conn.responseCode
            if (code in 200..299) {
                conn.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
            } else {
                Log.w(TAG, "httpGet ${urlStr.substringBefore('?')} returned HTTP $code")
                null
            }
        } catch (t: Throwable) {
            Log.e(TAG, "httpGet failed for ${urlStr.substringBefore('?')}", t)
            null
        } finally {
            try { conn?.disconnect() } catch (_: Throwable) {}
        }
    }

    private fun dimenPx(name: String): Int {
        val id = resources.getIdentifier(name, "dimen", "android")
        return if (id > 0) resources.getDimensionPixelSize(id) else 0
    }

    // --- Auto-advancing numeric-only date input (DDMMYYYY) ---

    fun openNumericDatePicker(initialIso: String) {
        runOnUiThread {
            safeCall("openNumericDatePicker") {
                if (isFinishing || isDestroyed) {
                    onDatePickerCancelled()
                    return@safeCall
                }

                val parsed = try {
                    LocalDate.parse(initialIso.trim())
                } catch (_: Throwable) {
                    LocalDate.now().plusDays(5)
                }

                val dateDone = AtomicBoolean(false)
                val density = resources.displayMetrics.density

                fun makeNumBox(value: String, maxLen: Int, hintText: String, weight: Float): EditText {
                    return EditText(this).apply {
                        inputType = InputType.TYPE_CLASS_NUMBER
                        filters = arrayOf(InputFilter.LengthFilter(maxLen))
                        hint = hintText
                        textSize = 20f
                        gravity = Gravity.CENTER
                        setTextColor(Color.parseColor("#16241E"))
                        setText(value)
                        setSelectAllOnFocus(true)
                        setPadding((8 * density).toInt(), (12 * density).toInt(), (8 * density).toInt(), (12 * density).toInt())
                        layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, weight)
                    }
                }

                fun makeSep(): TextView {
                    return TextView(this).apply {
                        text = "-"
                        textSize = 20f
                        setTextColor(Color.parseColor("#5C6F65"))
                        setPadding((6 * density).toInt(), 0, (6 * density).toInt(), 0)
                        gravity = Gravity.CENTER
                    }
                }

                val dayInput = makeNumBox(String.format(Locale.US, "%02d", parsed.dayOfMonth), 2, "DD", 1f)
                val monthInput = makeNumBox(String.format(Locale.US, "%02d", parsed.monthValue), 2, "MM", 1f)
                val yearInput = makeNumBox(String.format(Locale.US, "%04d", parsed.year), 4, "YYYY", 1.5f)

                fun bindAutoAdvance(current: EditText, maxLen: Int, next: EditText) {
                    current.addTextChangedListener(object : TextWatcher {
                        override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
                        override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
                        override fun afterTextChanged(s: Editable?) {
                            safeCall("autoAdvance") {
                                if (s != null && s.length == maxLen && current.hasFocus()) {
                                    next.requestFocus()
                                }
                            }
                        }
                    })
                }

                fun bindBackOnEmpty(current: EditText, prev: EditText) {
                    current.setOnKeyListener { _, keyCode, event ->
                        if (keyCode == KeyEvent.KEYCODE_DEL &&
                            event.action == KeyEvent.ACTION_DOWN &&
                            current.text.isNullOrEmpty()
                        ) {
                            prev.requestFocus()
                            true
                        } else {
                            false
                        }
                    }
                }

                bindAutoAdvance(dayInput, 2, monthInput)
                bindAutoAdvance(monthInput, 2, yearInput)
                bindBackOnEmpty(monthInput, dayInput)
                bindBackOnEmpty(yearInput, monthInput)

                val row = LinearLayout(this).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER
                    val pad = (20 * density).toInt()
                    setPadding(pad, (16 * density).toInt(), pad, (8 * density).toInt())
                    addView(dayInput)
                    addView(makeSep())
                    addView(monthInput)
                    addView(makeSep())
                    addView(yearInput)
                }

                val dialog = AlertDialog.Builder(
                    this,
                    android.R.style.Theme_DeviceDefault_Light_Dialog_Alert
                )
                    .setTitle("Expiry date (DD - MM - YYYY)")
                    .setView(row)
                    .setPositiveButton("Done") { _, _ ->
                        val d = dayInput.text.toString().toIntOrNull()
                        val m = monthInput.text.toString().toIntOrNull()
                        val rawY = yearInput.text.toString().toIntOrNull()
                        val y = when {
                            rawY == null -> null
                            rawY in 0..99 -> 2000 + rawY
                            else -> rawY
                        }
                        val validIso = if (y != null && m != null && d != null && y in 2000..2100) {
                            try {
                                val dt = LocalDate.of(y, m, d)
                                String.format(Locale.US, "%04d-%02d-%02d", dt.year, dt.monthValue, dt.dayOfMonth)
                            } catch (_: Throwable) {
                                null
                            }
                        } else {
                            null
                        }

                        if (dateDone.compareAndSet(false, true)) {
                            if (validIso != null) {
                                safeCall("onDatePicked") { onDatePicked(validIso) }
                            } else {
                                Toast.makeText(this, "Invalid date", Toast.LENGTH_SHORT).show()
                                safeCall("onDatePickerCancelled") { onDatePickerCancelled() }
                            }
                        }
                    }
                    .setNegativeButton("Cancel") { _, _ ->
                        if (dateDone.compareAndSet(false, true)) {
                            safeCall("onDatePickerCancelled") { onDatePickerCancelled() }
                        }
                    }
                    .create()

                dialog.setOnDismissListener {
                    if (dateDone.compareAndSet(false, true)) {
                        safeCall("onDatePickerCancelled") { onDatePickerCancelled() }
                    }
                }

                dialog.window?.setSoftInputMode(
                    WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE
                )
                dialog.show()
                dayInput.requestFocus()
                dayInput.post {
                    safeCall("showSoftInput") {
                        val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
                        imm.showSoftInput(dayInput, InputMethodManager.SHOW_IMPLICIT)
                    }
                }
            }
        }
    }

    // --- Shared Camera2 scanner (Barcode, Expiry Date OCR, Quick Scan, Identify) ---

    fun startBarcodeScan() = requestCameraAndScan(ScanMode.BARCODE)
    fun startExpiryDateScan() = requestCameraAndScan(ScanMode.EXPIRY_DATE)
    fun startQuickScan() = requestCameraAndScan(ScanMode.QUICK_SCAN)
    fun startIdentifyScan() = requestCameraAndScan(ScanMode.IDENTIFY)

    private fun requestCameraAndScan(mode: ScanMode) {
        runOnUiThread {
            safeCall("requestCameraAndScan") {
                if (isFinishing || isDestroyed) {
                    notifyCancelForSession(mode, quickBarcodeDone = false)
                    return@safeCall
                }
                pendingScanMode = mode
                if (checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
                    requestPermissions(arrayOf(Manifest.permission.CAMERA), REQ_CAMERA)
                } else {
                    showScannerDialog(mode)
                }
            }
        }
    }

    private fun notifyCancelForSession(initialMode: ScanMode, quickBarcodeDone: Boolean) {
        when (initialMode) {
            ScanMode.BARCODE -> safeCall("onBarcodeCancelled") { onBarcodeCancelled() }
            ScanMode.EXPIRY_DATE -> safeCall("onDatePickerCancelled") { onDatePickerCancelled() }
            ScanMode.IDENTIFY -> safeCall("onIdentifyCancelled") { onIdentifyCancelled() }
            ScanMode.QUICK_SCAN -> {
                if (!quickBarcodeDone) {
                    safeCall("onBarcodeCancelled") { onBarcodeCancelled() }
                }
                safeCall("onDatePickerCancelled") { onDatePickerCancelled() }
            }
        }
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == REQ_CAMERA) {
            val mode = pendingScanMode
            if (grantResults.isNotEmpty() && grantResults[0] == PackageManager.PERMISSION_GRANTED) {
                window.decorView.post {
                    safeCall("showScannerDialogAfterPermission") { showScannerDialog(mode) }
                }
            } else {
                notifyCancelForSession(mode, quickBarcodeDone = false)
            }
        }
    }

    private fun showScannerDialog(requestedMode: ScanMode) {
        closeScanner(notifyCancel = false)

        val quick = requestedMode == ScanMode.QUICK_SCAN
        val startPhase = when (requestedMode) {
            ScanMode.EXPIRY_DATE -> ScanMode.EXPIRY_DATE
            ScanMode.IDENTIFY -> ScanMode.IDENTIFY
            else -> ScanMode.BARCODE
        }

        isQuickScanSession = quick
        quickBarcodePhaseDone.set(false)
        captureIdentifyRequested.set(false)
        activeScanMode = startPhase
        scanFinished.set(false)
        decodeInFlight.set(false)
        lastOcrCandidate = null
        lastOcrStreak = 0
        lastDecodeMs = 0L

        if (startPhase == ScanMode.EXPIRY_DATE || quick || startPhase == ScanMode.IDENTIFY) {
            textRecognizer = TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS)
        }
        if (startPhase == ScanMode.IDENTIFY) {
            val opts = ImageLabelerOptions.Builder()
                .setConfidenceThreshold(0.45f)
                .build()
            imageLabeler = ImageLabeling.getClient(opts)
        }

        val density = resources.displayMetrics.density
        val topPad = (getTopInsetDp() * density).toInt() + (16 * density).toInt()
        val botPad = (getBottomInsetDp() * density).toInt() + (24 * density).toInt()

        val root = FrameLayout(this).apply {
            setBackgroundColor(Color.BLACK)
        }

        val textureView = TextureView(this)
        root.addView(
            textureView,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
        )

        val guide = View(this).apply {
            background = GradientDrawable().apply {
                setColor(Color.TRANSPARENT)
                setStroke((3 * density).toInt(), Color.parseColor("#3DD68C"))
                cornerRadius = 16 * density
            }
        }
        val (guideW, guideH) = when (startPhase) {
            ScanMode.EXPIRY_DATE -> Pair((resources.displayMetrics.widthPixels * 0.86f).toInt(), (96 * density).toInt())
            ScanMode.IDENTIFY -> Pair((resources.displayMetrics.widthPixels * 0.78f).toInt(), (resources.displayMetrics.widthPixels * 0.78f).toInt())
            else -> Pair((resources.displayMetrics.widthPixels * 0.80f).toInt(), (160 * density).toInt())
        }
        root.addView(guide, FrameLayout.LayoutParams(guideW, guideH, Gravity.CENTER))
        guideView = guide

        val hint = TextView(this).apply {
            text = when {
                quick -> "Step 1/2 — Point at the barcode"
                startPhase == ScanMode.EXPIRY_DATE -> "Point at the printed expiration date"
                startPhase == ScanMode.IDENTIFY -> "Center produce or front label, then tap Capture"
                else -> "Hold barcode steady inside the green frame"
            }
            setTextColor(Color.WHITE)
            textSize = 15f
            gravity = Gravity.CENTER
            setPadding(32, topPad, 32, 24)
            setShadowLayer(6f, 0f, 2f, Color.BLACK)
        }
        hintLabel = hint
        root.addView(
            hint,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.TOP
            )
        )

        val btnRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER
        }

        val cancelBtn = Button(this).apply {
            text = "Cancel"
            setTextColor(Color.WHITE)
            setBackgroundColor(Color.parseColor("#CC16241E"))
            setPadding((22 * density).toInt(), (10 * density).toInt(), (22 * density).toInt(), (10 * density).toInt())
            setOnClickListener { closeScanner(notifyCancel = true) }
        }
        btnRow.addView(cancelBtn)

        if (quick) {
            val skipBtn = Button(this).apply {
                text = "Skip → Date"
                setTextColor(Color.WHITE)
                setBackgroundColor(Color.parseColor("#CC1B7455"))
                setPadding((20 * density).toInt(), (10 * density).toInt(), (20 * density).toInt(), (10 * density).toInt())
                layoutParams = LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.WRAP_CONTENT,
                    ViewGroup.LayoutParams.WRAP_CONTENT
                ).apply { leftMargin = (12 * density).toInt() }
                setOnClickListener {
                    if (quickBarcodePhaseDone.compareAndSet(false, true)) {
                        safeCall("onBarcodeCancelledForSkip") { onBarcodeCancelled() }
                        transitionToExpiryPhase(bannerText = "Step 2/2 — Point at the expiration date")
                    }
                }
            }
            skipButton = skipBtn
            btnRow.addView(skipBtn)
        } else if (startPhase == ScanMode.IDENTIFY) {
            val captureBtn = Button(this).apply {
                text = "Capture"
                setTextColor(Color.WHITE)
                setBackgroundColor(Color.parseColor("#EE1B7455"))
                setPadding((28 * density).toInt(), (10 * density).toInt(), (28 * density).toInt(), (10 * density).toInt())
                layoutParams = LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.WRAP_CONTENT,
                    ViewGroup.LayoutParams.WRAP_CONTENT
                ).apply { leftMargin = (12 * density).toInt() }
                setOnClickListener {
                    hintLabel?.text = "Analyzing..."
                    captureIdentifyRequested.set(true)
                }
            }
            skipButton = captureBtn
            btnRow.addView(captureBtn)
        } else {
            skipButton = null
        }

        val rowParams = FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
            Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL
        ).apply {
            bottomMargin = botPad
        }
        root.addView(btnRow, rowParams)

        val dialog = Dialog(this, android.R.style.Theme_Black_NoTitleBar_Fullscreen).apply {
            setContentView(root)
            setCancelable(true)
            setOnDismissListener {
                releaseCamera()
                if (scanFinished.compareAndSet(false, true)) {
                    val sessionMode = if (isQuickScanSession) ScanMode.QUICK_SCAN else activeScanMode
                    notifyCancelForSession(sessionMode, quickBarcodePhaseDone.get())
                }
            }
        }
        scannerDialog = dialog

        textureView.surfaceTextureListener = object : TextureView.SurfaceTextureListener {
            override fun onSurfaceTextureAvailable(surface: SurfaceTexture, width: Int, height: Int) {
                openCamera(textureView, root)
            }
            override fun onSurfaceTextureSizeChanged(surface: SurfaceTexture, width: Int, height: Int) {}
            override fun onSurfaceTextureDestroyed(surface: SurfaceTexture): Boolean {
                releaseCamera()
                return true
            }
            override fun onSurfaceTextureUpdated(surface: SurfaceTexture) {}
        }

        dialog.show()
        dialog.window?.setLayout(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT
        )
        if (textureView.isAvailable) {
            openCamera(textureView, root)
        }
    }

    private fun transitionToExpiryPhase(bannerText: String) {
        val density = resources.displayMetrics.density
        if (textRecognizer == null) {
            textRecognizer = TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS)
        }
        lastOcrCandidate = null
        lastOcrStreak = 0
        lastDecodeMs = System.currentTimeMillis() + 200L

        guideView?.let { gv ->
            val params = gv.layoutParams as? FrameLayout.LayoutParams
            if (params != null) {
                params.width = (resources.displayMetrics.widthPixels * 0.86f).toInt()
                params.height = (96 * density).toInt()
                gv.layoutParams = params
            }
        }
        skipButton?.visibility = View.GONE
        hintLabel?.text = bannerText
        activeScanMode = ScanMode.EXPIRY_DATE
        scanFinished.set(false)
    }

    private fun sensorRotationDegrees(chars: CameraCharacteristics): Int {
        val sensor = chars.get(CameraCharacteristics.SENSOR_ORIENTATION) ?: 90
        val rotConst = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            display?.rotation ?: Surface.ROTATION_0
        } else {
            @Suppress("DEPRECATION")
            windowManager.defaultDisplay?.rotation ?: Surface.ROTATION_0
        }
        val displayDeg = when (rotConst) {
            Surface.ROTATION_90 -> 90
            Surface.ROTATION_180 -> 180
            Surface.ROTATION_270 -> 270
            else -> 0
        }
        return (sensor - displayDeg + 360) % 360
    }

    @SuppressLint("MissingPermission")
    private fun openCamera(textureView: TextureView, feedbackView: View) {
        if (cameraDevice != null || scanFinished.get()) return
        try {
            val manager = getSystemService(Context.CAMERA_SERVICE) as CameraManager
            val cameraId = manager.cameraIdList.firstOrNull { id ->
                manager.getCameraCharacteristics(id).get(CameraCharacteristics.LENS_FACING) ==
                    CameraCharacteristics.LENS_FACING_BACK
            } ?: manager.cameraIdList.firstOrNull() ?: run {
                closeScanner(notifyCancel = true)
                return
            }

            val chars = manager.getCameraCharacteristics(cameraId)
            val rotationDeg = sensorRotationDegrees(chars)
            val map = chars.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)
            val sizes = map?.getOutputSizes(ImageFormat.YUV_420_888) ?: emptyArray()
            val chosen = chooseScanSize(sizes)
            Log.i(TAG, "Opening camera (quick=$isQuickScanSession, mode=$activeScanMode) $cameraId at ${chosen.width}x${chosen.height} rot=$rotationDeg")

            val thread = HandlerThread("crisper-camera").also { it.start() }
            cameraThread = thread
            val handler = Handler(thread.looper)
            cameraHandler = handler

            val reader = ImageReader.newInstance(chosen.width, chosen.height, ImageFormat.YUV_420_888, 2)
            imageReader = reader
            reader.setOnImageAvailableListener({ ir ->
                val img = try {
                    ir.acquireLatestImage()
                } catch (t: Throwable) {
                    Log.e(TAG, "acquireLatestImage failed", t)
                    null
                } ?: return@setOnImageAvailableListener

                val curMode = activeScanMode

                if (curMode == ScanMode.IDENTIFY) {
                    if (scanFinished.get() || !captureIdentifyRequested.compareAndSet(true, false)) {
                        try { img.close() } catch (_: Throwable) {}
                        return@setOnImageAvailableListener
                    }
                    val labeler = imageLabeler
                    val recognizer = textRecognizer
                    if (labeler == null || recognizer == null) {
                        try { img.close() } catch (_: Throwable) {}
                        notifyCancelForSession(ScanMode.IDENTIFY, quickBarcodeDone = false)
                        runOnUiThread { closeScanner(notifyCancel = false) }
                        return@setOnImageAvailableListener
                    }
                    if (!scanFinished.compareAndSet(false, true)) {
                        try { img.close() } catch (_: Throwable) {}
                        return@setOnImageAvailableListener
                    }
                    try {
                        val inputImage = InputImage.fromMediaImage(img, rotationDeg)
                        val pending = AtomicInteger(2)
                        var labelsCsv = ""
                        var ocrText = ""

                        fun finishOne() {
                            if (pending.decrementAndGet() == 0) {
                                try { img.close() } catch (_: Throwable) {}
                                Log.i(TAG, "Identify labels=$labelsCsv")
                                runOnUiThread {
                                    safeCall("onIdentifyResult") {
                                        feedbackView.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
                                        onIdentifyResult(labelsCsv, ocrText)
                                    }
                                    closeScanner(notifyCancel = false)
                                }
                            }
                        }

                        labeler.process(inputImage)
                            .addOnSuccessListener { labels ->
                                labelsCsv = labels.joinToString(",") { lbl ->
                                    "${lbl.text.replace(',', ' ').replace(':', ' ')}:${String.format(Locale.US, "%.2f", lbl.confidence)}"
                                }
                            }
                            .addOnFailureListener { e -> Log.e(TAG, "ML Kit labeler failed", e) }
                            .addOnCompleteListener { finishOne() }

                        recognizer.process(inputImage)
                            .addOnSuccessListener { visionText ->
                                ocrText = visionText.text
                            }
                            .addOnFailureListener { e -> Log.e(TAG, "ML Kit OCR failed during identify", e) }
                            .addOnCompleteListener { finishOne() }
                    } catch (t: Throwable) {
                        Log.e(TAG, "Identify frame setup failed", t)
                        try { img.close() } catch (_: Throwable) {}
                        runOnUiThread {
                            notifyCancelForSession(ScanMode.IDENTIFY, quickBarcodeDone = false)
                            closeScanner(notifyCancel = false)
                        }
                    }
                    return@setOnImageAvailableListener
                }

                val now = System.currentTimeMillis()
                val minInterval = if (curMode == ScanMode.EXPIRY_DATE) 180L else 90L
                if (scanFinished.get() || now - lastDecodeMs < minInterval || !decodeInFlight.compareAndSet(false, true)) {
                    try { img.close() } catch (_: Throwable) {}
                    return@setOnImageAvailableListener
                }
                lastDecodeMs = now

                if (curMode == ScanMode.BARCODE) {
                    try {
                        val yBytes = extractYPlane(img.planes[0], img.width, img.height)
                        val code = try {
                            decodeLumaFrame(yBytes, img.width, img.height)
                        } catch (t: Throwable) {
                            Log.e(TAG, "decodeLumaFrame failed", t)
                            null
                        }
                        if (!code.isNullOrEmpty() && scanFinished.compareAndSet(false, true)) {
                            Log.i(TAG, "Decoded barcode: $code (quick=$isQuickScanSession)")
                            if (isQuickScanSession && quickBarcodePhaseDone.compareAndSet(false, true)) {
                                runOnUiThread {
                                    safeCall("quickBarcodeHit") {
                                        feedbackView.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
                                        onBarcodeResult(code)
                                        transitionToExpiryPhase(
                                            bannerText = "✓ $code — Step 2/2: Point at expiry date"
                                        )
                                    }
                                }
                            } else {
                                runOnUiThread {
                                    safeCall("onBarcodeResult") {
                                        feedbackView.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
                                        onBarcodeResult(code)
                                    }
                                    closeScanner(notifyCancel = false)
                                }
                            }
                        }
                    } catch (t: Throwable) {
                        Log.e(TAG, "barcode frame failed", t)
                    } finally {
                        try { img.close() } catch (_: Throwable) {}
                        decodeInFlight.set(false)
                    }
                } else {
                    val recognizer = textRecognizer
                    if (recognizer == null) {
                        try { img.close() } catch (_: Throwable) {}
                        decodeInFlight.set(false)
                        return@setOnImageAvailableListener
                    }
                    try {
                        val inputImage = InputImage.fromMediaImage(img, rotationDeg)
                        recognizer.process(inputImage)
                            .addOnSuccessListener { visionText ->
                                if (scanFinished.get() || activeScanMode != ScanMode.EXPIRY_DATE) return@addOnSuccessListener
                                val raw = visionText.text
                                if (raw.isBlank()) return@addOnSuccessListener
                                val parsed = try {
                                    parseExpiryDate(raw)
                                } catch (t: Throwable) {
                                    Log.e(TAG, "parseExpiryDate failed", t)
                                    null
                                }
                                if (!parsed.isNullOrEmpty()) {
                                    if (parsed == lastOcrCandidate) {
                                        lastOcrStreak += 1
                                    } else {
                                        lastOcrCandidate = parsed
                                        lastOcrStreak = 1
                                    }
                                    runOnUiThread {
                                        hintLabel?.text = "Detected $parsed — hold steady..."
                                    }
                                    if (lastOcrStreak >= 2 && scanFinished.compareAndSet(false, true)) {
                                        Log.i(TAG, "Scanned expiry date: $parsed")
                                        runOnUiThread {
                                            safeCall("onDatePickedFromOcr") {
                                                feedbackView.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
                                                onDatePicked(parsed)
                                            }
                                            closeScanner(notifyCancel = false)
                                        }
                                    }
                                }
                            }
                            .addOnFailureListener { e ->
                                Log.e(TAG, "ML Kit OCR failed", e)
                            }
                            .addOnCompleteListener {
                                try { img.close() } catch (_: Throwable) {}
                                decodeInFlight.set(false)
                            }
                    } catch (t: Throwable) {
                        Log.e(TAG, "OCR frame setup failed", t)
                        try { img.close() } catch (_: Throwable) {}
                        decodeInFlight.set(false)
                    }
                }
            }, handler)

            manager.openCamera(cameraId, object : CameraDevice.StateCallback() {
                override fun onOpened(device: CameraDevice) {
                    cameraDevice = device
                    startPreviewSession(device, textureView, chosen, reader, handler)
                }

                override fun onDisconnected(device: CameraDevice) {
                    device.close()
                    cameraDevice = null
                    runOnUiThread { closeScanner(notifyCancel = true) }
                }

                override fun onError(device: CameraDevice, error: Int) {
                    Log.e(TAG, "CameraDevice onError: $error")
                    device.close()
                    cameraDevice = null
                    runOnUiThread { closeScanner(notifyCancel = true) }
                }
            }, handler)
        } catch (t: Throwable) {
            Log.e(TAG, "openCamera failed", t)
            closeScanner(notifyCancel = true)
        }
    }

    private fun startPreviewSession(
        device: CameraDevice,
        textureView: TextureView,
        chosen: Size,
        reader: ImageReader,
        handler: Handler
    ) {
        try {
            val st = textureView.surfaceTexture ?: return
            st.setDefaultBufferSize(chosen.width, chosen.height)
            val previewSurface = Surface(st)
            val analysisSurface = reader.surface

            val request = device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply {
                addTarget(previewSurface)
                addTarget(analysisSurface)
                set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE)
                set(CaptureRequest.CONTROL_AE_MODE, CaptureRequest.CONTROL_AE_MODE_ON)
            }

            @Suppress("DEPRECATION")
            device.createCaptureSession(
                listOf(previewSurface, analysisSurface),
                object : CameraCaptureSession.StateCallback() {
                    override fun onConfigured(session: CameraCaptureSession) {
                        if (cameraDevice == null) return
                        captureSession = session
                        safeCall("setRepeatingRequest") {
                            session.setRepeatingRequest(request.build(), null, handler)
                        }
                    }

                    override fun onConfigureFailed(session: CameraCaptureSession) {
                        Log.e(TAG, "Camera capture session configure failed")
                        runOnUiThread { closeScanner(notifyCancel = true) }
                    }
                },
                handler
            )
        } catch (t: Throwable) {
            Log.e(TAG, "startPreviewSession failed", t)
            runOnUiThread { closeScanner(notifyCancel = true) }
        }
    }

    private fun chooseScanSize(sizes: Array<Size>): Size {
        val good = sizes.filter { it.width in 960..1920 && it.height in 540..1080 }
        return good.minByOrNull { kotlin.math.abs(it.width * it.height - 1280 * 720) }
            ?: sizes.minByOrNull { kotlin.math.abs(it.width * it.height - 1280 * 720) }
            ?: Size(1280, 720)
    }

    private fun extractYPlane(plane: android.media.Image.Plane, width: Int, height: Int): ByteArray {
        val out = ByteArray(width * height)
        val buf = plane.buffer
        val rowStride = plane.rowStride
        val pixelStride = plane.pixelStride
        buf.rewind()
        if (pixelStride == 1 && rowStride == width) {
            buf.get(out, 0, minOf(width * height, buf.remaining()))
        } else {
            val rowBuf = ByteArray(rowStride)
            for (y in 0 until height) {
                val remaining = buf.remaining()
                if (remaining <= 0) break
                val toRead = minOf(rowStride, remaining)
                buf.get(rowBuf, 0, toRead)
                val dstOff = y * width
                for (x in 0 until width) {
                    val srcIdx = x * pixelStride
                    if (srcIdx < toRead) {
                        out[dstOff + x] = rowBuf[srcIdx]
                    }
                }
            }
        }
        return out
    }

    private fun closeScanner(notifyCancel: Boolean) {
        val sessionMode = if (isQuickScanSession) ScanMode.QUICK_SCAN else activeScanMode
        val bcDone = quickBarcodePhaseDone.get()
        releaseCamera()
        val d = scannerDialog
        scannerDialog = null
        hintLabel = null
        guideView = null
        skipButton = null
        if (!notifyCancel) {
            scanFinished.set(true)
        }
        if (d != null && d.isShowing) {
            safeCall("dismissScanner") { d.dismiss() }
        }
        if (notifyCancel && scanFinished.compareAndSet(false, true)) {
            notifyCancelForSession(sessionMode, bcDone)
        }
    }

    private fun releaseCamera() {
        safeCall("closeCaptureSession") { captureSession?.close() }
        captureSession = null
        safeCall("closeCameraDevice") { cameraDevice?.close() }
        cameraDevice = null
        safeCall("closeImageReader") { imageReader?.close() }
        imageReader = null
        safeCall("closeTextRecognizer") { textRecognizer?.close() }
        textRecognizer = null
        safeCall("closeImageLabeler") { imageLabeler?.close() }
        imageLabeler = null
        safeCall("quitCameraThread") { cameraThread?.quitSafely() }
        cameraThread = null
        cameraHandler = null
    }
}
