package ge.transcribe

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.PixelFormat
import android.graphics.drawable.GradientDrawable
import android.util.AttributeSet
import android.view.ContextThemeWrapper
import android.view.Gravity
import android.view.LayoutInflater
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.ScrollView
import android.widget.TextView

/** As tall as its text up to [lines] lines (and never over half the screen), then the text scrolls. */
class ShortScrollView(context: Context, attrs: AttributeSet?) : ScrollView(context, attrs) {
    var lines = Overlay.SMALL
        set(value) { field = value; requestLayout() }

    /** Keeps the newest line in view, unless the user has scrolled back to read. */
    private var follow = true

    override fun onMeasure(w: Int, h: Int) {
        super.onMeasure(w, MeasureSpec.UNSPECIFIED)
        // Real line heights: Georgian letters come from another font, taller than TextView.lineHeight says.
        val text = (getChildAt(0) as TextView).layout ?: return
        val half = resources.displayMetrics.heightPixels / 2
        var from = maxOf(0, text.lineCount - lines)
        while (text.height - text.getLineTop(from) > half) from++
        super.onMeasure(w, MeasureSpec.makeMeasureSpec(text.height - text.getLineTop(from), MeasureSpec.EXACTLY))
    }

    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
        val end = follow
        super.onLayout(changed, l, t, r, b)
        if (end) scrollTo(0, getChildAt(0).height)
    }

    override fun onScrollChanged(x: Int, y: Int, oldX: Int, oldY: Int) {
        super.onScrollChanged(x, y, oldX, oldY)
        follow = getChildAt(0).height - height - y < 8
    }

    fun toEnd() { follow = true; requestLayout() }
}

/** The card on top of other apps. Drag its top to move it; place and size are remembered. Use from the main thread only. */
@SuppressLint("ClickableViewAccessibility", "InflateParams")
class Overlay(private val context: Context, private val onClear: () -> Unit, private val onStop: () -> Unit) {
    enum class Mood(val color: Int) { WAITING(R.color.card_soft), READY(R.color.ready), LIVE(R.color.live) }

    private val windows = context.getSystemService(WindowManager::class.java)
    private val saved = context.getSharedPreferences("card", Context.MODE_PRIVATE)
    private val params = WindowManager.LayoutParams(
        WindowManager.LayoutParams.MATCH_PARENT, WindowManager.LayoutParams.WRAP_CONTENT,
        WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
        WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE,
        PixelFormat.TRANSLUCENT,
    ).apply { gravity = Gravity.TOP; y = saved.getInt("y", (8 * context.resources.displayMetrics.density).toInt()) }

    val root: View = LayoutInflater.from(ContextThemeWrapper(Lang.wrap(context), R.style.App)).inflate(R.layout.card, null)
    private val status = root.findViewById<TextView>(R.id.status)
    private val dot = root.findViewById<View>(R.id.dot)
    private val ground = (root as ViewGroup).getChildAt(0)
    private val content = root.findViewById<View>(R.id.content)
    private val body = root.findViewById<TextView>(R.id.text)
    private val scroll = root.findViewById<ShortScrollView>(R.id.scroll)
    private val size = root.findViewById<View>(R.id.size)
    private val withText = listOf(content, size, root.findViewById(R.id.copy), root.findViewById(R.id.clear))   // shown only then

    init {
        root.findViewById<View>(R.id.copy).setOnClickListener { TextOut.copy(context, body.text); status.setText(R.string.copied) }
        root.findViewById<View>(R.id.clear).setOnClickListener { clear() }
        root.findViewById<View>(R.id.stop).setOnClickListener { onStop() }
        resize(saved.getInt("lines", SMALL))
        size.setOnClickListener {
            resize(if (scroll.lines == SMALL) TALL else SMALL)
            saved.edit().putInt("lines", scroll.lines).apply()
        }
        var startY = 0f
        var from = 0
        root.findViewById<View>(R.id.bar).setOnTouchListener { _, e ->
            when (e.actionMasked) {
                MotionEvent.ACTION_DOWN -> { startY = e.rawY; from = params.y }
                MotionEvent.ACTION_MOVE -> {
                    params.y = (from + e.rawY - startY).toInt().coerceIn(0, lowest())
                    windows.updateViewLayout(root, params)
                }
                MotionEvent.ACTION_UP -> saved.edit().putInt("y", params.y).apply()
            }
            true
        }
    }

    /** Low enough to be out of the way, with the handle still in reach. */
    private fun lowest() = (context.resources.displayMetrics.heightPixels * 0.8).toInt()

    fun show() {
        params.y = params.y.coerceIn(0, lowest())
        windows.addView(root, params)
    }

    private fun resize(lines: Int) {
        scroll.lines = lines
        size.rotation = if (lines == SMALL) 0f else 180f
        size.contentDescription = root.context.getString(if (lines == SMALL) R.string.taller else R.string.shorter)
        scroll.toEnd()
    }

    fun status(message: String, mood: Mood) {
        status.text = message
        dot.background.mutate().setTint(context.getColor(mood.color))
        val live = mood == Mood.LIVE
        status.setTextColor(context.getColor(if (live) R.color.live_ink else R.color.card_soft))
        val edge = if (live) (2.5f * context.resources.displayMetrics.density).toInt() else 0
        (ground.background.mutate() as GradientDrawable).setStroke(edge, context.getColor(R.color.live))
    }

    fun text(text: String) {
        body.text = text
        for (v in withText) v.visibility = View.VISIBLE
    }

    fun remove() { if (root.isAttachedToWindow) windows.removeView(root) }

    private fun clear() {
        body.text = ""
        scroll.toEnd()
        for (v in withText) v.visibility = View.GONE
        onClear()
    }

    companion object {
        const val SMALL = 4   // lines of text
        const val TALL = 12
    }
}
