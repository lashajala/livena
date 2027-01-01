package ge.transcribe

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.inputmethodservice.InputMethodService
import android.text.InputType
import android.text.TextUtils
import android.view.ContextThemeWrapper
import android.view.KeyEvent
import android.view.LayoutInflater
import android.view.MotionEvent
import android.view.View
import android.view.WindowInsets
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.ImageButton
import android.widget.TextView

/** A keyboard without letters: it listens as soon as it opens and types what was said into the text field. */
class VoiceKeyboard : InputMethodService(), Dictation.Listener {
    private var view: View? = null
    private var dictation: Dictation? = null
    private var words: Context = this
    private var light: RecordLight? = null
    private var awake: StayAwake? = null
    private val typed = Typed()

    private fun ready() = checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED

    @SuppressLint("InflateParams")
    override fun onCreateInputView(): View {
        val v = LayoutInflater.from(ContextThemeWrapper(this, R.style.App)).inflate(R.layout.keyboard, null)
        light?.still()
        light = RecordLight(v.findViewById(R.id.mic), v.findViewById(R.id.mic_halo))
        awake?.show(false)
        awake = StayAwake(v)
        view = v
        name(v)
        v.findViewById<View>(R.id.mic).setOnClickListener { if (dictation == null) start() else stop() }
        v.findViewById<View>(R.id.back).setOnClickListener { goBack() }
        v.findViewById<View>(R.id.enter).setOnClickListener { enter() }
        v.findViewById<View>(R.id.undo).setOnClickListener { currentInputConnection?.let(typed::undo); showUndo() }
        showUndo()
        val delete = v.findViewById<View>(R.id.delete)
        val again = object : Runnable {
            override fun run() {
                if (!isInputViewShown) return   // the keyboard closed with the finger still down
                sendDownUpKeyEvents(KeyEvent.KEYCODE_DEL)
                delete.postDelayed(this, 60)
            }
        }
        delete.setOnClickListener { sendDownUpKeyEvents(KeyEvent.KEYCODE_DEL) }
        delete.setOnLongClickListener { again.run(); true }
        delete.setOnTouchListener { _, e ->
            if (e.actionMasked == MotionEvent.ACTION_UP || e.actionMasked == MotionEvent.ACTION_CANCEL) delete.removeCallbacks(again)
            false
        }
        v.setOnApplyWindowInsetsListener { _, insets ->
            if (android.os.Build.VERSION.SDK_INT >= 30)
                v.setPadding(0, 0, 0, insets.getInsets(WindowInsets.Type.systemBars()).bottom)
            insets
        }
        // A view made while the keyboard window is already up (after turning the phone) is not told the insets by itself.
        v.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
            override fun onViewAttachedToWindow(attached: View) = attached.requestApplyInsets()
            override fun onViewDetachedFromWindow(detached: View) {}
        })
        return v
    }

    /** Takes the language chosen in the app; all other words on the keyboard come from [show]. */
    private fun name(v: View) {
        words = Lang.wrap(this)
        for ((id, text) in listOf(R.id.back to R.string.key_back, R.id.undo to R.string.undo,
            R.id.delete to R.string.key_delete, R.id.enter to R.string.key_enter))
            v.findViewById<View>(id).contentDescription = words.getString(text)
    }

    override fun onEvaluateFullscreenMode() = false

    override fun onStartInputView(info: EditorInfo, restarting: Boolean) {
        super.onStartInputView(info, restarting)
        if (restarting && dictation != null) return
        dictation?.cancel()
        dictation = null
        typed.forget()
        showUndo()
        // The language may have been changed in the app since the keys were made.
        view?.let(::name)
        if (isPassword(info)) show(words.getString(R.string.type_password), "", false) else start()
    }

    override fun onFinishInputView(finishing: Boolean) {
        super.onFinishInputView(finishing)
        dictation?.cancel()   // the field is gone, there is nowhere to type
        dictation = null
        light?.show(false)
        awake?.show(false)
    }

    private fun start() {
        if (isPassword(currentInputEditorInfo)) return
        if (!ready()) {
            show(words.getString(R.string.type_setup), "", false)
            startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            return
        }
        dictation = Dictation(this, this)
        show(words.getString(R.string.mic_starting), "", true)
    }

    private fun stop() { dictation?.stop(); show(words.getString(R.string.mic_finishing), null, true) }

    override fun onListening() = show(words.getString(R.string.type_speak), null, dictation != null)
    override fun onLive(text: String) = show(words.getString(R.string.listening), text, true)
    override fun onPhrase(text: String) {
        currentInputConnection?.let { typed.type(text, it) }
        showUndo()
        show(words.getString(R.string.type_speak), "", true)
    }
    override fun onError(message: String) { dictation = null; show(message, "", false) }
    override fun onEnd() { dictation = null; show(words.getString(R.string.type_off), "", false) }

    private fun showUndo() {
        view?.findViewById<View>(R.id.undo)?.run { isEnabled = typed.any; alpha = if (typed.any) 1f else 0.4f }
    }

    /** [text] null keeps what is shown. */
    private fun show(status: String, text: String?, on: Boolean) {
        val v = view ?: return
        line(v, status, text)
        light?.show(on && dictation?.recording == true)
        awake?.show(on)
        v.findViewById<ImageButton>(R.id.mic).run {
            setImageResource(if (on) R.drawable.ic_stop else R.drawable.ic_mic)
            contentDescription = words.getString(if (on) R.string.stop else R.string.speak)
        }
    }

    companion object {
        /** The one line above the keys: the end of [text] if there are words, else [status]. [text] null keeps the words shown. */
        fun line(v: View, status: String, text: String?) {
            val state = v.findViewById<TextView>(R.id.status)
            val words = v.findViewById<TextView>(R.id.text)
            state.text = status
            if (text != null) words.text =
                if (words.width == 0) text else TextUtils.ellipsize(text, words.paint, words.width.toFloat(), TextUtils.TruncateAt.START)
            state.visibility = if (words.text.isEmpty()) View.VISIBLE else View.INVISIBLE
        }
    }

    private fun goBack() {
        if (android.os.Build.VERSION.SDK_INT < 28 || !switchToPreviousInputMethod())
            getSystemService(InputMethodManager::class.java).showInputMethodPicker()
    }

    /** Send, search and so on where the field has such a key, else a new line. */
    private fun enter() {
        if (!sendDefaultEditorAction(true)) currentInputConnection?.commitText("\n", 1)
    }

    private fun isPassword(info: EditorInfo?): Boolean {
        val type = info?.inputType ?: return false
        val variation = type and InputType.TYPE_MASK_VARIATION
        return when (type and InputType.TYPE_MASK_CLASS) {
            InputType.TYPE_CLASS_TEXT -> variation == InputType.TYPE_TEXT_VARIATION_PASSWORD ||
                variation == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD || variation == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD
            InputType.TYPE_CLASS_NUMBER -> variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD
            else -> false
        }
    }
}
