package ge.transcribe

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.projection.MediaProjectionConfig
import android.media.projection.MediaProjectionManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.text.Editable
import android.text.TextWatcher
import android.view.View
import android.view.WindowInsets
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.TextView

/** Three modes, one tab each. A mode first shows the setup it still needs, one card each, then its own controls. */
class MainActivity : Activity(), Dictation.Listener {
    private enum class Mode(val tab: Int) { LISTEN(R.id.tab_listen), DICTATE(R.id.tab_dictate), KEYBOARD(R.id.tab_keyboard) }

    private var mode = Mode.LISTEN
    private var keyboardOpen = false
    private var dictation: Dictation? = null
    private var dictatedBefore = ""
    private var cleared = ""   // what Undo brings back
    private lateinit var dictated: EditText
    private lateinit var box: TextBox
    private lateinit var steps: LinearLayout
    private lateinit var audio: Step
    private lateinit var overlay: Step
    private lateinit var keyboard: Step
    private lateinit var listenLight: RecordLight
    private lateinit var micLight: RecordLight
    private lateinit var awake: StayAwake

    /** One setup card: open with its button while it is the current one, a single line with a check when done. */
    private inner class Step(name: String, private val why: String, private val action: String, click: () -> Unit) {
        val view: View = layoutInflater.inflate(R.layout.step, steps, false).also { steps.addView(it) }
        private val button = view.findViewById<TextView>(R.id.act)
        init {
            view.findViewById<TextView>(R.id.name).text = name
            button.text = action
            button.setOnClickListener { click() }
        }
        fun show(needed: Boolean, done: Boolean, current: Boolean) {
            val open = current && !done
            view.visible(needed)
            view.alpha = if (done || current) 1f else 0.55f
            view.findViewById<View>(R.id.check).visible(done)
            view.findViewById<TextView>(R.id.why).run { visible(open); text = why }
            button.visible(open)
        }
    }

    override fun attachBaseContext(base: Context) {
        super.attachBaseContext(base)
        Lang.override(base)?.let(::applyOverrideConfiguration)
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        ModelFiles.removeDownloaded(noBackupFilesDir)
        setContentView(R.layout.main)
        val screen = findViewById<View>(R.id.screen)
        if (Build.VERSION.SDK_INT >= 30) {
            window.setDecorFitsSystemWindows(false)
            screen.setOnApplyWindowInsetsListener { v, insets ->
                val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime() or WindowInsets.Type.displayCutout())
                v.setPadding(bars.left, bars.top, bars.right, bars.bottom)
                insets.isVisible(WindowInsets.Type.ime()).let { if (it != keyboardOpen) { keyboardOpen = it; refresh() } }
                WindowInsets.CONSUMED
            }
        }
        steps = findViewById(R.id.steps)
        audio = Step(getString(R.string.step_audio),
            getString(R.string.step_audio_why),
            getString(R.string.allow)) {
            requestPermissions(
                if (Build.VERSION.SDK_INT >= 33) arrayOf(Manifest.permission.RECORD_AUDIO, Manifest.permission.POST_NOTIFICATIONS)
                else arrayOf(Manifest.permission.RECORD_AUDIO), ASK_AUDIO)
        }
        overlay = Step(getString(R.string.step_top),
            getString(R.string.step_top_why),
            getString(R.string.open_setting)) {
            startActivity(Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.parse("package:$packageName")))
        }
        keyboard = Step(getString(R.string.step_keyboard),
            getString(R.string.step_keyboard_why),
            getString(R.string.open_setting)) { startActivity(Intent(Settings.ACTION_INPUT_METHOD_SETTINGS)) }

        val saved = getPreferences(MODE_PRIVATE)
        mode = Mode.entries.getOrElse(saved.getInt("mode", 0)) { Mode.LISTEN }
        for (m in Mode.entries) findViewById<View>(m.tab).setOnClickListener {
            dictation?.stop()
            mode = m
            saved.edit().putInt("mode", m.ordinal).apply()
            refresh()
        }

        findViewById<View>(R.id.language).setOnClickListener {
            Lang.choose(this, getString(R.string.other_language_tag))
            recreate()
        }

        dictated = findViewById(R.id.dictated)
        box = findViewById(R.id.dictated_box)
        awake = StayAwake(box)
        findViewById<View>(R.id.mic).setOnClickListener { if (dictation == null) startDictation() else stopDictation() }
        findViewById<View>(R.id.dictate_copy).setOnClickListener { TextOut.copy(this, dictated.text) }
        findViewById<View>(R.id.dictate_share).setOnClickListener { TextOut.share(this, dictated.text) }
        findViewById<View>(R.id.dictate_clear).setOnClickListener {
            val text = dictated.text.toString()
            dictation?.cancel()
            onEnd()
            dictated.setText("")
            cleared = text
            showActions()
        }
        findViewById<View>(R.id.dictate_undo).setOnClickListener {
            dictated.setText(cleared)
            dictated.setSelection(dictated.length())
        }
        cleared = state?.getString("cleared").orEmpty()
        dictated.addTextChangedListener(object : TextWatcher {
            override fun afterTextChanged(s: Editable) = showActions()
            override fun beforeTextChanged(s: CharSequence, start: Int, count: Int, after: Int) {}
            override fun onTextChanged(s: CharSequence, start: Int, before: Int, count: Int) {}
        })
        showActions()
        findViewById<TextView>(R.id.how).setText(R.string.keyboard_how)
        findViewById<View>(R.id.choose).setOnClickListener { getSystemService(InputMethodManager::class.java).showInputMethodPicker() }

        findViewById<View>(R.id.toggle).setOnClickListener {
            if (CaptureService.running) stopService(Intent(this, CaptureService::class.java)) else askCapture()
        }
        listenLight = RecordLight(findViewById(R.id.toggle), findViewById(R.id.halo))
        micLight = RecordLight(findViewById(R.id.mic), findViewById(R.id.mic_halo))
    }

    override fun onResume() {
        super.onResume()
        CaptureService.onRunningChanged = { refresh() }
        refresh()
    }

    private fun startDictation() {
        dictatedBefore = dictated.text.toString().trimEnd()
        dictated.clearFocus()
        dictated.isEnabled = false   // the text changes by itself now
        box.toEnd()
        dictation = Dictation(this, this)
        micLabel(true, getString(R.string.mic_starting))
    }

    private fun stopDictation() { dictation?.stop(); micLabel(true, getString(R.string.mic_finishing)) }

    override fun onListening() { if (dictation != null) micLabel(true, getString(R.string.mic_on)) }
    override fun onLive(text: String) = showDictated(text)
    override fun onPhrase(text: String) { showDictated(text); dictatedBefore = dictated.text.toString() }
    override fun onError(message: String) { onEnd(); micLabel(false, message) }
    override fun onEnd() {
        if (dictation == null) return
        dictation = null
        dictated.isEnabled = true
        micLabel(false, getString(R.string.mic_off))
    }

    /** Copy, Share and Clear work when there is text. After Clear, Undo is there until new words come. */
    private fun showActions() {
        val some = dictated.text.isNotEmpty()
        if (some) cleared = ""
        for (id in listOf(R.id.dictate_copy, R.id.dictate_share, R.id.dictate_clear)) findViewById<View>(id).run {
            isEnabled = some
            alpha = if (some) 1f else 0.4f
        }
        findViewById<View>(R.id.dictate_clear).visible(cleared.isEmpty())
        findViewById<View>(R.id.dictate_undo).visible(cleared.isNotEmpty())
    }

    override fun onSaveInstanceState(out: Bundle) { super.onSaveInstanceState(out); out.putString("cleared", cleared) }

    private fun showDictated(text: String) {
        dictated.setText(if (dictatedBefore.isEmpty()) text else "$dictatedBefore $text")
        dictated.setSelection(dictated.length())
        if (dictation != null) awake.show(true)
    }

    private fun micLabel(on: Boolean, label: String) {
        // Changing the language restarts the screen, which would cut off the words being spoken.
        findViewById<View>(R.id.language).visibility = if (on) View.INVISIBLE else View.VISIBLE
        findViewById<TextView>(R.id.mic_label).text = label
        micLight.show(on && dictation?.recording == true)
        awake.show(on)
        findViewById<ImageButton>(R.id.mic).run {
            setImageResource(if (on) R.drawable.ic_stop else R.drawable.ic_mic)
            contentDescription = getString(if (on) R.string.stop else R.string.speak)
        }
    }

    override fun onDestroy() { dictation?.cancel(); micLight.still(); super.onDestroy() }

    // The keyboard picker is a separate window: when it closes, the chosen keyboard may have changed.
    override fun onWindowFocusChanged(on: Boolean) { super.onWindowFocusChanged(on); if (on) refresh() }

    override fun onPause() {
        super.onPause()
        dictation?.stop()   // Android gives no microphone to an app that is not on screen
        CaptureService.onRunningChanged = null
        listenLight.still()
    }

    private fun hasAudio() = checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED

    private fun refresh() {
        val heard = hasAudio()
        val onTop = Settings.canDrawOverlays(this)
        val keyboardOn = getSystemService(InputMethodManager::class.java).enabledInputMethodList.any { it.packageName == packageName }
        val listen = mode == Mode.LISTEN
        val typing = mode == Mode.KEYBOARD
        audio.show(true, heard, true)
        overlay.show(listen, onTop, heard)
        keyboard.show(typing, keyboardOn, heard)

        val ready = heard && (onTop || !listen) && (keyboardOn || !typing)
        for (m in Mode.entries) findViewById<View>(m.tab).isSelected = m == mode
        findViewById<View>(R.id.dictate).visible(ready && mode == Mode.DICTATE)
        findViewById<View>(R.id.keyboard).visible(ready && typing)
        if (dictation == null && ready && mode == Mode.DICTATE) micLabel(false, getString(R.string.mic_off))
        val running = CaptureService.running
        steps.visible(!ready)
        findViewById<View>(R.id.ready).visible(ready && listen)
        findViewById<View>(R.id.hint).visible(!keyboardOpen)   // leaves its room to the text
        findViewById<TextView>(R.id.hint).text = when {
            mode == Mode.DICTATE -> getString(R.string.hint_dictate)
            typing -> getString(R.string.hint_keyboard)
            running -> getString(R.string.hint_running)
            else -> getString(R.string.hint_listen)
        }
        findViewById<ImageButton>(R.id.toggle).run {
            setImageResource(if (running) R.drawable.ic_stop else R.drawable.ic_wave)
            contentDescription = getString(if (running) R.string.stop else R.string.start)
        }
        findViewById<TextView>(R.id.toggle_label).text = if (running) getString(R.string.toggle_on) else getString(R.string.toggle_off)
        findViewById<TextView>(R.id.footer).run {
            visible(!(running && listen) && !keyboardOpen)
            text = if (ready && listen) getString(R.string.footer_listen)
                else getString(R.string.footer)
        }
        listenLight.show(running && ready && listen)
    }

    private fun askCapture() {
        val m = getSystemService(MediaProjectionManager::class.java)
        // Whole screen, not "a single app": otherwise only the chosen app would be heard.
        val ask = if (Build.VERSION.SDK_INT >= 34) m.createScreenCaptureIntent(MediaProjectionConfig.createConfigForDefaultDisplay())
            else m.createScreenCaptureIntent()
        @Suppress("DEPRECATION") startActivityForResult(ask, ASK_CAPTURE)
    }

    override fun onRequestPermissionsResult(code: Int, permissions: Array<out String>, results: IntArray) {
        super.onRequestPermissionsResult(code, permissions, results)
        // After two refusals Android stops asking, so send the user to the app's settings page.
        if (!hasAudio() && !shouldShowRequestPermissionRationale(Manifest.permission.RECORD_AUDIO))
            startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:$packageName")))
        refresh()
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(code: Int, result: Int, data: Intent?) {
        if (code != ASK_CAPTURE || result != RESULT_OK || data == null) return
        startForegroundService(Intent(this, CaptureService::class.java).putExtra(CaptureService.EXTRA_DATA, data))
        moveTaskToBack(true)
    }

    private fun View.visible(on: Boolean) { visibility = if (on) View.VISIBLE else View.GONE }

    private companion object { const val ASK_AUDIO = 1; const val ASK_CAPTURE = 2 }
}
