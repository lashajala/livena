package ge.transcribe

import android.Manifest
import android.app.Application
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Insets
import android.graphics.Rect
import android.os.Looper
import android.view.LayoutInflater
import android.view.MotionEvent
import android.view.View
import android.view.WindowInsets
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodInfo
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.TextView
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowSettings
import java.io.File
import java.time.Duration

/** Draws the screens to app/build/screens, to look at them without a phone. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w412dp-h892dp-xhdpi")
class ScreensTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()

    private fun save(v: View, name: String) {
        val b = Bitmap.createBitmap(v.width, v.height, Bitmap.Config.ARGB_8888)
        v.draw(Canvas(b))
        File("build/screens").mkdirs()
        File("build/screens/$name.png").outputStream().use { b.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private fun main(name: String, tab: Int = R.id.tab_listen, change: (MainActivity) -> Unit = {}) {
        val a = Robolectric.buildActivity(MainActivity::class.java).setup().get()
        a.findViewById<View>(tab).performClick()
        change(a)
        shadowOf(Looper.getMainLooper()).idle()
        save(a.window.decorView, name)
    }

    private fun finishSetup() {
        shadowOf(app).grantPermissions(Manifest.permission.RECORD_AUDIO)
        ShadowSettings.setCanDrawOverlays(true)
    }

    @Test fun setup() {
        main("setup1")
        shadowOf(app).grantPermissions(Manifest.permission.RECORD_AUDIO)
        ShadowSettings.setCanDrawOverlays(true)
        main("setup3")
    }

    @Test fun ready() { finishSetup(); main("ready") }

    @Test @Config(qualifiers = "+night") fun night() { finishSetup(); main("ready-night") }

    @Test fun dictate() {
        finishSetup()
        main("dictate", R.id.tab_dictate) { it.onPhrase("გამარჯობა!"); it.onLive("დღეს საღამოს შვიდ საათზე შევხვდეთ?")
            assertEquals("გამარჯობა! დღეს საღამოს შვიდ საათზე შევხვდეთ?", it.findViewById<TextView>(R.id.dictated).text.toString()) }
    }

    /** However long the text gets, the box and the record button stay where they are, and the text scrolls. */
    @Test fun dictateLong() {
        finishSetup()
        val c = Robolectric.buildActivity(MainActivity::class.java).setup()
        fun <T : View> view(id: Int): T = c.get().findViewById(id)
        fun settle() = shadowOf(Looper.getMainLooper()).idle()
        fun place(id: Int) = Rect().also { view<View>(id).getGlobalVisibleRect(it) }
        view<View>(R.id.tab_dictate).performClick(); settle()
        val box = view<TextBox>(R.id.dictated_box)
        val before = listOf(R.id.dictated_box, R.id.mic).map(::place)
        fun same() { settle(); assertEquals(before, listOf(R.id.dictated_box, R.id.mic).map(::place))
            assertEquals(false, view<View>(R.id.screen).canScrollVertically(1)) }
        val long = "ახალი წელი თუ დამდეგი, რა მნიშვნელობა აქვს, გილოცავთ ორივეს, მრავალს დაესწარით. ".repeat(12).trim()
        c.get().onPhrase(long); same()
        save(c.get().window.decorView, "dictate-long")
        assertEquals(true, box.canScrollVertically(-1)); assertEquals(false, box.canScrollVertically(1))   // the newest words
        c.get().onLive(long); same()
        assertEquals(false, box.canScrollVertically(1))
        box.scrollTo(0, 50); c.get().onLive("$long $long"); same()
        assertEquals(50, box.scrollY)                              // unless the user scrolled back
        box.toEnd(); same()
        assertEquals(false, box.canScrollVertically(1))
        view<View>(R.id.dictate_clear).performClick(); same()
        assertEquals(0, box.scrollY)
    }

    /** The same on the Keyboard page, with and without the Livena keyboard: its box scrolls, not the page. */
    @Test @Config(qualifiers = "+ka") fun tryLong() {
        finishSetup()
        shadowOf(app.getSystemService(InputMethodManager::class.java)).setEnabledInputMethodInfoList(
            listOf(InputMethodInfo(app.packageName, ".VoiceKeyboard", "Geo", null)))
        val a = Robolectric.buildActivity(MainActivity::class.java).setup().get()
        fun settle() = shadowOf(Looper.getMainLooper()).idle()
        val box = a.findViewById<View>(R.id.try_box); val text = a.findViewById<TextView>(R.id.try_it)
        a.findViewById<View>(R.id.tab_keyboard).performClick(); settle()
        fun bars(keyboard: Int) {
            val i = WindowInsets.Builder().setInsets(WindowInsets.Type.statusBars(), Insets.of(0, 32 * 2, 0, 0))
                .setInsets(WindowInsets.Type.ime(), Insets.of(0, 0, 0, keyboard * 2)).setVisible(WindowInsets.Type.ime(), keyboard > 0)
            a.findViewById<View>(R.id.screen).dispatchApplyWindowInsets(i.build()); settle()
        }
        for (keyboard in listOf(0, 114 + 48)) {
            text.text = ""; bars(keyboard)
            val before = Rect().also(box::getGlobalVisibleRect)
            save(a.window.decorView, "try-$keyboard")
            text.requestFocus(); text.append("გამარჯობა, როგორ ხარ? ".repeat(40)); settle()
            save(a.window.decorView, "try-long-$keyboard")
            assertEquals(before, Rect().also(box::getGlobalVisibleRect))
            for (way in listOf(-1, 1)) assertEquals(false, a.findViewById<View>(R.id.screen).canScrollVertically(way))
            assertEquals(true, box.canScrollVertically(-1)); assertEquals(false, box.canScrollVertically(1))   // the cursor, at the end
        }
    }

    /** With little room, as when the phone lies on its side, the whole screen scrolls, but the box is still not taller for long text. */
    @Test @Config(qualifiers = "w892dp-h412dp-land-xhdpi") fun dictateSideways() {
        finishSetup()
        main("dictate-sideways", R.id.tab_dictate) {
            it.onPhrase("გამარჯობა, როგორ ხარ? ".repeat(100))
            shadowOf(Looper.getMainLooper()).idle()
            assertEquals(180 * 2, it.findViewById<View>(R.id.dictated_box).height)
            assertEquals(true, it.findViewById<View>(R.id.screen).canScrollVertically(1))
        }
    }

    /** A finger scrolls the text, not the screen, also while dictation has the text locked. */
    @Test @Config(qualifiers = "w892dp-h412dp-land-xhdpi") fun dictateTouch() {
        finishSetup()
        main("x", R.id.tab_dictate) {
            it.onPhrase("გამარჯობა, როგორ ხარ? ".repeat(100))
            it.findViewById<View>(R.id.dictated).isEnabled = false
            shadowOf(Looper.getMainLooper()).idle()
            val box = it.findViewById<View>(R.id.dictated_box); val screen = it.findViewById<View>(R.id.screen)
            val end = box.scrollY
            val at = Rect().also(box::getGlobalVisibleRect)
            for (step in 0..10) {
                val what = when (step) { 0 -> MotionEvent.ACTION_DOWN; 10 -> MotionEvent.ACTION_UP; else -> MotionEvent.ACTION_MOVE }
                it.dispatchTouchEvent(MotionEvent.obtain(0, step * 50L, what, at.exactCenterX(), at.top + 50f + minOf(step, 9) * 20, 0))
            }
            assertEquals(true, box.scrollY < end - 50)
            assertEquals(0, screen.scrollY)
        }
    }

    /** The phone does not lock by itself during dictation, in the app and with the keyboard. */
    @Test fun awake() {
        finishSetup()
        val a = Robolectric.buildActivity(MainActivity::class.java).setup().get()
        val box = a.findViewById<View>(R.id.dictated_box)
        a.findViewById<View>(R.id.tab_dictate).performClick()
        assertEquals(false, box.keepScreenOn)
        a.findViewById<View>(R.id.mic).performClick()
        assertEquals(true, box.keepScreenOn)
        box.keepScreenOn = false; a.onLive("გამარჯობა")
        assertEquals(true, box.keepScreenOn)
        a.onEnd()
        assertEquals(false, box.keepScreenOn)

        val k = Robolectric.buildService(VoiceKeyboard::class.java).create().get()
        val v = k.onCreateInputView()
        k.onStartInputView(EditorInfo(), false)
        assertEquals(true, v.keepScreenOn)
        v.keepScreenOn = false; k.onLive("გამარჯობა")
        assertEquals(true, v.keepScreenOn)
        k.onFinishInputView(true)
        assertEquals(false, v.keepScreenOn)
    }

    /** It may lock again two minutes after the last new words. */
    @Test fun awakeForgotten() {
        finishSetup()
        main("x") {
            val v = it.findViewById<View>(R.id.screen)
            fun pass(seconds: Long) = shadowOf(Looper.getMainLooper()).idleFor(Duration.ofSeconds(seconds))
            val awake = StayAwake(v)
            awake.show(true); pass(100); awake.show(true); pass(100)
            assertEquals(true, v.keepScreenOn)
            pass(30)
            assertEquals(false, v.keepScreenOn)
        }
    }

    /** Clear can be taken back, also after turning the phone, until there are new words. */
    @Test fun undo() {
        finishSetup()
        val c = Robolectric.buildActivity(MainActivity::class.java).setup()
        fun <T : View> view(id: Int): T = c.get().findViewById(id)
        fun text() = view<TextView>(R.id.dictated).text.toString()
        view<View>(R.id.tab_dictate).performClick()
        assertEquals(false, view<View>(R.id.dictate_clear).isEnabled)
        c.get().onPhrase("გამარჯობა!")
        assertEquals(true, view<View>(R.id.dictate_copy).isEnabled)
        view<View>(R.id.dictate_clear).performClick()
        assertEquals("", text())
        shadowOf(Looper.getMainLooper()).idle()
        save(c.get().window.decorView, "dictate-undo")
        c.recreate()
        assertEquals(View.VISIBLE, view<View>(R.id.dictate_undo).visibility)
        view<View>(R.id.dictate_undo).performClick()
        assertEquals("გამარჯობა!", text())
        assertEquals(View.GONE, view<View>(R.id.dictate_undo).visibility)
        view<View>(R.id.dictate_clear).performClick()
        c.get().onLive("ახალი")
        assertEquals(View.GONE, view<View>(R.id.dictate_undo).visibility)
        assertEquals(View.VISIBLE, view<View>(R.id.dictate_clear).visibility)
    }

    @Test fun keyboard() {
        finishSetup()
        main("keyboard-setup", R.id.tab_keyboard)
        shadowOf(app.getSystemService(InputMethodManager::class.java)).setEnabledInputMethodInfoList(
            listOf(InputMethodInfo(app.packageName, ".VoiceKeyboard", "Geo", null)))
        main("keyboard", R.id.tab_keyboard)
        app.setTheme(R.style.App)
        val v = LayoutInflater.from(app).inflate(R.layout.keyboard, null)
        v.findViewById<android.widget.ImageButton>(R.id.mic).setImageResource(R.drawable.ic_stop)
        fun lay() { v.measure(View.MeasureSpec.makeMeasureSpec(824, View.MeasureSpec.EXACTLY), 0); v.layout(0, 0, v.measuredWidth, v.measuredHeight) }
        lay()
        val status = v.findViewById<TextView>(R.id.status); val text = v.findViewById<TextView>(R.id.text)
        VoiceKeyboard.line(v, "Speak Georgian", ""); lay(); save(v, "ime-speak")
        assertEquals(View.VISIBLE, status.visibility)
        val height = v.height
        VoiceKeyboard.line(v, "Listening…", "დღეს საღამოს შვიდ საათზე შევხვდეთ ქალაქში და მერე ერთად წავიდეთ"); lay(); save(v, "ime")
        // The newest words stay, on one line, and the keyboard keeps its height and its middle button.
        assertEquals(View.INVISIBLE, status.visibility)
        assertEquals(true, text.text.startsWith("…") && text.text.endsWith("წავიდეთ"))
        assertEquals(1, text.lineCount)
        assertEquals(height, v.height)
        assertEquals(true, height <= 114 * 2)
        val mic = v.findViewById<View>(R.id.mic)
        assertEquals(v.width / 2, mic.left + mic.width / 2)
        VoiceKeyboard.line(v, "Finishing…", null)
        assertEquals(true, text.text.endsWith("წავიდეთ"))
    }

    @Test fun card() {
        var cleared = 0
        val o = Overlay(app, { cleared++ }, {})
        fun draw(name: String) {
            o.root.measure(View.MeasureSpec.makeMeasureSpec(824, View.MeasureSpec.EXACTLY), 0)
            o.root.layout(0, 0, o.root.measuredWidth, o.root.measuredHeight)
            save(o.root, name)
        }
        o.status("Ready. Play a voice message.", Overlay.Mood.READY); draw("card-ready")
        o.status("Listening…", Overlay.Mood.LIVE)
        o.text("გამარჯობა, როგორ ხარ? დღეს საღამოს შვიდ საათზე შევხვდეთ ქალაქში და მერე ერთად წავიდეთ."); draw("card-text")
        val long = "ახალი წელი თუ დამდეგი, რა მნიშვნელობა აქვს, გილოცავთ ორივეს, მრავალს დაესწარით. ".repeat(12)
        o.text(long); draw("card-long")
        val scroll = o.root.findViewById<ShortScrollView>(R.id.scroll)
        val body = o.root.findViewById<TextView>(R.id.text)
        fun linesShown() = body.layout.getLineForVertical(scroll.scrollY + scroll.height - 1) - body.layout.getLineForVertical(scroll.scrollY) + 1
        fun atEnd() = scroll.scrollY + scroll.height == body.height
        assertEquals(4, linesShown()); assertEquals(true, atEnd())
        o.text("$long $long"); draw("x")
        assertEquals(4, linesShown()); assertEquals(true, atEnd())   // the newest text stays in view
        scroll.scrollTo(0, 0); o.text("$long $long $long"); draw("x")
        assertEquals(0, scroll.scrollY)                              // unless the user scrolled back
        o.root.findViewById<View>(R.id.size).performClick(); draw("card-tall")
        assertEquals(12, linesShown()); assertEquals(true, atEnd())
        o.root.findViewById<View>(R.id.size).performClick(); draw("x")
        assertEquals(4, linesShown())
        o.root.findViewById<View>(R.id.clear).performClick()
        assertEquals(1, cleared)
        assertEquals("", o.root.findViewById<TextView>(R.id.text).text.toString())
        for (id in listOf(R.id.content, R.id.copy, R.id.clear, R.id.size)) assertEquals(View.GONE, o.root.findViewById<View>(id).visibility)
    }

    @Test @Config(qualifiers = "+ka", fontScale = 1.2f) fun georgianLarge() {
        finishSetup()
        main("ka-large", R.id.tab_dictate)
        val o = Overlay(app, {}, {})
        o.text("გამარჯობა, როგორ ხარ?")
        // What is said while there is text must fit next to the icons.
        for (s in listOf(R.string.listening, R.string.card_improving, R.string.card_no_speech, R.string.copied, R.string.card_done)) {
            o.status(app.getString(s), Overlay.Mood.READY)
            o.root.measure(View.MeasureSpec.makeMeasureSpec(824, View.MeasureSpec.EXACTLY), 0)
            o.root.layout(0, 0, o.root.measuredWidth, o.root.measuredHeight)
            val l = o.root.findViewById<TextView>(R.id.status).layout
            assertEquals(app.getString(s), 0, l.getEllipsisCount(l.lineCount - 1))
        }
        save(o.root, "ka-card-large")
    }

    @Test @Config(qualifiers = "+ka") fun georgian() {
        main("ka-setup1")
        finishSetup()
        main("ka-ready")
        main("ka-dictate", R.id.tab_dictate) { it.onPhrase("გამარჯობა!") }
        main("ka-dictate-empty", R.id.tab_dictate)
        main("ka-keyboard-setup", R.id.tab_keyboard)
        shadowOf(app.getSystemService(InputMethodManager::class.java)).setEnabledInputMethodInfoList(
            listOf(InputMethodInfo(app.packageName, ".VoiceKeyboard", "Geo", null)))
        main("ka-keyboard", R.id.tab_keyboard)
        val o = Overlay(app, {}, {})
        o.status(app.getString(R.string.card_ready), Overlay.Mood.READY)
        o.text("გამარჯობა, როგორ ხარ?")
        o.root.measure(View.MeasureSpec.makeMeasureSpec(824, View.MeasureSpec.EXACTLY), 0)
        o.root.layout(0, 0, o.root.measuredWidth, o.root.measuredHeight)
        save(o.root, "ka-card")
    }

    /** The button wins over the phone's language, on the screen, the card and after a restart. */
    @Test fun language() {
        finishSetup()
        fun tab(a: MainActivity) = a.findViewById<TextView>(R.id.tab_listen).text.toString()
        fun copy() = Overlay(app, {}, {}).root.findViewById<View>(R.id.copy).contentDescription.toString()
        val c = Robolectric.buildActivity(MainActivity::class.java).setup()
        assertEquals("Listen", tab(c.get())); assertEquals("Copy", copy())
        c.get().findViewById<TextView>(R.id.dictated).text = "გამარჯობა"
        c.get().findViewById<View>(R.id.language).performClick()
        c.recreate()
        assertEquals("მოსმენა", tab(c.get())); assertEquals("კოპირება", copy())
        assertEquals("გამარჯობა", c.get().findViewById<TextView>(R.id.dictated).text.toString())
        assertEquals("მოსმენა", tab(Robolectric.buildActivity(MainActivity::class.java).setup().get()))
        c.get().findViewById<View>(R.id.language).performClick()
        c.recreate()
        assertEquals("Listen", tab(c.get())); assertEquals("Copy", copy())
    }

    /** Undo takes back phrase by phrase, and nothing that was changed by hand. */
    @Test fun undoKey() {
        val field = EditText(app).apply { setText("ok"); setSelection(2) }
        val c = object : BaseInputConnection(field, true) { override fun getEditable() = field.editableText }
        val typed = Typed()
        fun text() = field.text.toString()
        typed.type("გამარჯობა.", c); typed.type("როგორ ხარ?", c)
        assertEquals("ok გამარჯობა. როგორ ხარ?", text())
        typed.undo(c); assertEquals("ok გამარჯობა.", text())
        typed.undo(c); assertEquals("ok", text()); assertEquals(false, typed.any)
        typed.undo(c); assertEquals("ok", text())
        typed.type("ერთი", c); typed.type("ორი", c); c.deleteSurroundingText(1, 0)
        typed.undo(c); assertEquals("ok ერთი ორ", text()); assertEquals(false, typed.any)
    }

    @Test fun keyboardLanguage() {
        finishSetup()
        Lang.choose(app, "ka")
        val v = Robolectric.buildService(VoiceKeyboard::class.java).create().get().onCreateInputView()
        assertEquals("წაშლა", v.findViewById<View>(R.id.delete).contentDescription)
    }

    /** Red while recording, and blue again after it: the light alone, then the card. */
    @Test fun red() {
        finishSetup()
        app.setTheme(R.style.App)
        val v = LayoutInflater.from(app).inflate(R.layout.keyboard, null)
        val mic = v.findViewById<View>(R.id.mic); val halo = v.findViewById<View>(R.id.mic_halo)
        fun draw(name: String): Int {
            v.measure(View.MeasureSpec.makeMeasureSpec(824, View.MeasureSpec.EXACTLY), 0)
            v.layout(0, 0, v.measuredWidth, v.measuredHeight)
            v.jumpDrawablesToCurrentState()
            save(v, name)
            val b = Bitmap.createBitmap(mic.width, mic.height, Bitmap.Config.ARGB_8888); mic.draw(Canvas(b))
            return b.getPixel(mic.width / 2, 12)
        }
        val light = RecordLight(mic, halo)
        assertEquals(app.getColor(R.color.brand), draw("ime-idle"))
        light.show(true)
        assertEquals(View.VISIBLE, halo.visibility)
        assertEquals(app.getColor(R.color.record), draw("ime-red"))
        light.show(false)
        assertEquals(View.INVISIBLE, halo.visibility); assertEquals(1f, halo.scaleX)
        assertEquals(app.getColor(R.color.brand), draw("x"))

        for ((name, tab, button, ring) in listOf(listOf("dictate-red", R.id.tab_dictate, R.id.mic, R.id.mic_halo), listOf("listen-red", R.id.tab_listen, R.id.toggle, R.id.halo)))
            main(name as String, tab as Int) {
                RecordLight(it.findViewById(button as Int), it.findViewById(ring as Int)).show(true)
                it.window.decorView.jumpDrawablesToCurrentState()
            }

        val o = Overlay(app, {}, {})
        val status = o.root.findViewById<TextView>(R.id.status)
        o.status("Listening…", Overlay.Mood.LIVE)
        assertEquals(app.getColor(R.color.live_ink), status.currentTextColor)
        o.status("Ready", Overlay.Mood.READY)
        assertEquals(app.getColor(R.color.card_soft), status.currentTextColor)
    }

    @Test fun icon() {
        val row = android.widget.LinearLayout(app)
        val icon = app.getDrawable(R.mipmap.ic_launcher) as android.graphics.drawable.AdaptiveIconDrawable
        for (d in listOf(icon, icon.monochrome!!.also { it.setTint(android.graphics.Color.BLACK) }))
            row.addView(android.widget.ImageView(app).apply { setImageDrawable(d); setPadding(20, 20, 20, 20) }, 400, 400)
        row.setBackgroundColor(0xFFDDE3EA.toInt())
        row.measure(View.MeasureSpec.makeMeasureSpec(800, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(400, View.MeasureSpec.EXACTLY))
        row.layout(0, 0, 800, 400)
        save(row, "icon")
    }
}
